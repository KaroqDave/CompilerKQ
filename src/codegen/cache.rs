//! Persist a base snapshot per source and a smaller file of recent edits.
//! Local jumps are already patched in cached code. Calls and absolute
//! addresses still need the current translation unit's symbols.

use std::collections::HashMap;
use std::hash::Hasher;
use std::io::Read;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::{fs, io};

use super::{Ast, Codegen, DataRef, ExprId, FuncId, Function};
use crate::cache::{checksum, header};
use crate::diag::Error;
use crate::lexer::Lexer;
use crate::stats::Metric;

const MAGIC: &[u8] = b"kqcc\x02";

// Retain the complete stream of discriminants, lengths and integer fields.
// A collision in the table hash must never select another function's code.
#[derive(Default)]
struct Key(Vec<u8>);

impl Hasher for Key {
    fn write(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    // Derived Hash writes enum discriminants as machine words.
    fn write_isize(&mut self, value: isize) {
        if (0..255).contains(&value) {
            self.0.push(value as u8);
        } else {
            self.0.push(255);
            self.write(&value.to_le_bytes());
        }
    }

    fn finish(&self) -> u64 {
        checksum(&self.0)
    }
}

#[derive(Default)]
pub(super) struct Recording {
    start: usize,
    bytes: Vec<u8>,
}

impl Recording {
    pub(super) fn call(&mut self, at: usize, id: ExprId) {
        self.record(at, id, true);
    }

    pub(super) fn address(&mut self, at: usize, id: ExprId) {
        self.record(at, id, false);
    }

    fn record(&mut self, at: usize, id: ExprId, call: bool) {
        self.bytes.extend(((at - self.start) as u64).to_le_bytes());
        self.bytes.extend(id.0.to_le_bytes());
        self.bytes.push(u8::from(call));
    }
}

struct Entry<'a> {
    key: &'a [u8],
    code: &'a [u8],
    fixups: &'a [u8],
    prefix: usize,
    body: &'a [u8],
    called: &'a [u8],
    targets: &'a [u8],
    used: bool,
}

// A full hit has no expression tree. The declaration prefix fixes the
// numbering of functions, symbols and static storage at this point.
pub struct Cached<'a> {
    code: &'a [u8],
    called: &'a [u8],
    relocations: Vec<(usize, DataRef, bool)>,
}

impl Cached<'_> {
    pub fn called(&self) -> impl Iterator<Item = FuncId> + '_ {
        self.called
            .chunks_exact(4)
            .map(|id| FuncId(u32::from_le_bytes(id.try_into().unwrap())))
    }

    pub fn emit(self, out: &mut Codegen, id: FuncId) {
        let _timer = Metric::Cache.start();
        let start = out.asm.code.len();
        for (at, target, call) in self.relocations {
            bind(out, start + at, target, call);
        }
        out.asm.code.extend_from_slice(self.code);
        out.record_function(id, start);
        Metric::Reused.add(1);
        Metric::Skipped.add(1);
    }
}

fn bind(out: &mut Codegen, at: usize, target: DataRef, call: bool) {
    if let (true, DataRef::Function(id)) = (call, target) {
        out.calls.push((at, id));
    } else {
        out.asm.addresses.push((at, target));
    }
}

impl<'a> Entry<'a> {
    fn append(&self, out: &mut Vec<u8>, name: &[u8]) {
        append(out, name);
        append(out, self.key);
        append(out, self.code);
        append(out, self.fixups);
        out.extend((self.prefix as u64).to_le_bytes());
        append(out, self.body);
        append(out, self.called);
        append(out, self.targets);
    }

    fn resolve(&self, ast: Option<&Ast>, mut bind: impl FnMut(usize, DataRef, bool)) -> Option<()> {
        let mut targets = self.targets;
        let mut bytes = self.fixups;
        while !bytes.is_empty() {
            let (at, rest) = bytes.split_first_chunk()?;
            let at = u64::from_le_bytes(*at) as usize;
            let (index, rest) = rest.split_first_chunk()?;
            let (&kind, rest) = rest.split_first()?;
            bytes = rest;
            let target = if let Some(ast) = ast {
                ast.relocation(u32::from_le_bytes(*index))?
            } else {
                let (&tag, rest) = targets.split_first()?;
                let (value, rest) = rest.split_first_chunk()?;
                targets = rest;
                let value = u32::from_le_bytes(*value);
                match tag {
                    0 => DataRef::Bytes(value),
                    1 => DataRef::Zero(value),
                    2 => DataRef::Symbol(value),
                    3 => DataRef::Function(FuncId(value)),
                    _ => return None,
                }
            };
            match (kind, target) {
                (0, _) if self.code.get(at..)?.starts_with(&[0; 8]) => (),
                (1, DataRef::Function(_)) if self.code.get(at..)?.starts_with(&[0; 4]) => (),
                _ => return None,
            }
            bind(at, target, kind == 1);
        }
        Some(())
    }

    fn cached(&self) -> Option<Cached<'a>> {
        let mut cached = Cached {
            code: self.code,
            called: self.called,
            relocations: Vec::new(),
        };
        self.resolve(None, |at, target, call| {
            cached.relocations.push((at, target, call))
        })?;
        Some(cached)
    }
}

#[derive(Default)]
struct Snapshot<'a> {
    entries: HashMap<&'a [u8], Entry<'a>>,
    declarations: &'a [u8],
    mismatch: bool,
}

impl Snapshot<'_> {
    fn compare(&mut self, current: &[u8], start: usize) {
        self.mismatch |= self.declarations.get(start..current.len()) != Some(&current[start..]);
    }
}

pub struct Cache<'a> {
    pub trace: Option<crate::ripple::Trace>,
    path: PathBuf,
    snapshot: Snapshot<'a>,
    changes: Snapshot<'a>,
    key: Key,
    pending: Vec<u8>,
    base: &'a [u8],
    header_len: usize,
    declarations: Vec<u8>,
    source_start: usize,
    body: Vec<u8>,
    called: Vec<u8>,
    targets: Vec<u8>,
}

fn read_slice<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (len, rest) = input.split_first_chunk()?;
    let (value, rest) = rest.split_at_checked(u64::from_le_bytes(*len) as usize)?;
    *input = rest;
    Some(value)
}

fn append(out: &mut Vec<u8>, value: &[u8]) {
    out.extend((value.len() as u64).to_le_bytes());
    out.extend_from_slice(value);
}

// A concurrent writer may already have published a new update. Check
// the trailer on the same open file before reading a possibly stale payload.
fn read_changes(path: &Path, base_sum: &[u8], changes: &mut Vec<u8>) -> io::Result<()> {
    let file = fs::File::open(path)?;
    let Some(len) = file.metadata()?.len().checked_sub(8) else {
        return Ok(());
    };
    let mut sum = [0; 8];
    file.read_exact_at(&mut sum, len)?;
    if sum == base_sum {
        file.take(len).read_to_end(changes)?;
    }
    Ok(())
}

fn decode<'a>(bytes: &'a [u8], header: &[u8]) -> Option<Snapshot<'a>> {
    let (mut bytes, sum) = bytes.strip_prefix(header)?.split_last_chunk()?;
    if checksum(bytes) != u64::from_le_bytes(*sum) {
        return None;
    }
    let (payload, len) = bytes.split_last_chunk()?;
    let split = payload
        .len()
        .checked_sub(u64::from_le_bytes(*len) as usize)?;
    let declarations = &payload[split..];
    bytes = &payload[..split];
    let mut entries = HashMap::new();
    while !bytes.is_empty() {
        let name = read_slice(&mut bytes)?;
        let key = read_slice(&mut bytes)?;
        let code = read_slice(&mut bytes)?;
        let fixups = read_slice(&mut bytes)?;
        let (prefix, rest) = bytes.split_first_chunk()?;
        bytes = rest;
        let prefix = u64::from_le_bytes(*prefix) as usize;
        let body = read_slice(&mut bytes)?;
        let called = read_slice(&mut bytes)?;
        let targets = read_slice(&mut bytes)?;
        if code.is_empty() || prefix > declarations.len() || called.len() % 4 != 0 {
            return None;
        }
        entries.insert(
            name,
            Entry {
                key,
                code,
                fixups,
                prefix,
                body,
                called,
                targets,
                used: false,
            },
        );
    }
    Some(Snapshot {
        entries,
        declarations,
        mismatch: false,
    })
}

impl<'a> Cache<'a> {
    pub fn trace_path(&self) -> PathBuf {
        self.path.with_extension("ripple")
    }

    pub fn open(dir: &Path, input: &str, buffers: &'a mut [Vec<u8>; 2]) -> io::Result<Self> {
        let read = Metric::CacheRead.start();
        let source = fs::canonicalize(input)?;
        let id = checksum(source.as_os_str().as_encoded_bytes());
        let path = dir.join(format!("{id:016x}.kqcc"));
        let [base, changes] = buffers;
        let pending = header(MAGIC)?;
        let present = path.is_file();
        if present {
            *base = fs::read(&path)?;
        }
        drop(read);
        let unpack = |bytes| {
            Metric::CacheDecode.time(|| {
                decode(bytes, &pending).unwrap_or_else(|| {
                    Metric::SnapshotInvalid.add(1);
                    Snapshot::default()
                })
            })
        };
        let snapshot = if present {
            unpack(base)
        } else {
            Snapshot::default()
        };
        let read = Metric::CacheRead.start();
        let update = path.with_extension("changes");
        let changes = if !snapshot.entries.is_empty() && update.is_file() {
            read_changes(&update, &base[base.len() - 8..], changes)?;
            drop(read);
            unpack(changes)
        } else {
            drop(read);
            Snapshot::default()
        };
        Ok(Self {
            trace: None,
            path,
            snapshot,
            changes,
            declarations: Vec::new(),
            source_start: 0,
            body: Vec::new(),
            called: Vec::new(),
            targets: Vec::new(),
            key: Key::default(),
            base,
            header_len: pending.len(),
            pending,
        })
    }

    // Compare the entire visible declaration history once, in order.
    // Lengths distinguish an omitted body from a literal concatenation.
    fn context(&mut self, lexer: &mut Lexer, stateful: bool) {
        let start = self.declarations.len();
        self.declarations.extend([0; 8]);
        self.declarations.push(u8::from(stateful));
        lexer.save_input(&mut self.source_start, &mut self.declarations);
        let len = (self.declarations.len() - start - 8) as u64;
        self.declarations[start..start + 8].copy_from_slice(&len.to_le_bytes());
        self.snapshot.compare(&self.declarations, start);
        self.changes.compare(&self.declarations, start);
    }

    pub fn begin_body(
        &mut self,
        lexer: &mut Lexer,
        name: &str,
        functions: usize,
    ) -> Result<Option<Cached<'a>>, Error> {
        self.context(lexer, false);
        // Count one reason only after both the update and the base fail.
        let mut miss = Metric::BodyMissing;
        for snapshot in [&mut self.changes, &mut self.snapshot] {
            let Some(entry) = snapshot.entries.get_mut(name.as_bytes()) else {
                continue;
            };
            if entry.body.is_empty() {
                miss = Metric::BodyStateful;
                continue;
            }
            if snapshot.mismatch || entry.prefix != self.declarations.len() {
                miss = Metric::BodyContext;
                continue;
            }
            miss = Metric::BodyInvalid;
            let Some(cached) = entry.cached() else {
                continue;
            };
            if cached.called().any(|id| id.0 as usize >= functions) {
                continue;
            }
            if lexer.skip_body(&mut self.source_start, entry.body)? {
                if let Some(trace) = &self.trace {
                    trace.borrow_mut().skipped(name);
                }
                entry.used = true;
                return Ok(Some(cached));
            }
            // The stream may now be replaying a matched prefix.
            miss = Metric::BodyChanged;
            break;
        }
        miss.add(1);
        Ok(None)
    }

    pub fn end_body(&mut self, lexer: &mut Lexer, stateful: bool, called: &[FuncId]) {
        self.body.clear();
        self.called.clear();
        if stateful {
            self.context(lexer, true);
        } else {
            lexer.save_input(&mut self.source_start, &mut self.body);
            for id in called {
                self.called.extend(id.0.to_le_bytes());
            }
        }
    }

    pub(super) fn function(&mut self, out: &mut Codegen, func: &Function, ast: &Ast) {
        let timer = Metric::Cache.start();
        self.key.0.clear();
        ast.code_key(func, &mut self.key);
        let name = func.name.as_bytes();
        let start = out.asm.code.len();
        let mut reused = None;
        let mut miss = Metric::CodeMissing;
        for snapshot in [&mut self.changes, &mut self.snapshot] {
            let Some(entry) = snapshot.entries.get_mut(name) else {
                continue;
            };
            if entry.key != self.key.0 {
                miss = Metric::CodeChanged;
                continue;
            }
            let calls = out.calls.len();
            let addresses = out.asm.addresses.len();
            if entry
                .resolve(Some(ast), |at, target, call| {
                    bind(out, start + at, target, call)
                })
                .is_some()
            {
                out.asm.code.extend_from_slice(entry.code);
                Metric::Reused.add(1);
                if self.body.is_empty() && entry.body.is_empty() {
                    entry.used = true;
                    return;
                }
                reused = Some(entry.fixups);
                break;
            }
            miss = Metric::CodeInvalid;
            out.calls.truncate(calls);
            out.asm.addresses.truncate(addresses);
        }

        drop(timer);
        let fixups = if let Some(fixups) = reused {
            fixups
        } else {
            if let Some(trace) = &self.trace {
                trace.borrow_mut().generated(func.name);
            }
            miss.add(1);
            let recording = out.recording.get_or_insert_default();
            recording.start = start;
            recording.bytes.clear();
            Metric::Codegen.time(|| out.generate(func, ast));
            &out.recording.as_ref().unwrap().bytes
        };
        let _timer = Metric::CachePack.start();
        let mut entry = Entry {
            key: &self.key.0,
            code: &out.asm.code[start..],
            fixups,
            body: &self.body,
            prefix: if self.body.is_empty() {
                0
            } else {
                self.declarations.len()
            },
            called: &self.called,
            targets: &[],
            used: false,
        };
        if !self.body.is_empty() {
            self.targets.clear();
            entry
                .resolve(Some(ast), |_, target, _| {
                    let (tag, value) = match target {
                        DataRef::Bytes(n) => (0, n),
                        DataRef::Zero(n) => (1, n),
                        DataRef::Symbol(n) => (2, n),
                        DataRef::Function(id) => (3, id.0),
                    };
                    self.targets.push(tag);
                    self.targets.extend(value.to_le_bytes());
                })
                .expect("generated relocation");
            entry.targets = &self.targets;
        }
        entry.append(&mut self.pending, name);
        self.body.clear();
        self.called.clear();
    }

    pub fn finish(mut self) -> Option<(PathBuf, Vec<u8>)> {
        if self.pending.len() == self.header_len {
            return None;
        }
        // Keep small edits in one separate file. Once it would cover
        // half the base, fold the remaining entries into a new snapshot.
        for (name, entry) in self.changes.entries {
            if entry.used {
                entry.append(&mut self.pending, name);
            }
        }
        let update = self.pending.len() + self.declarations.len() < self.base.len() / 2
            && self.snapshot.entries.values().any(|entry| entry.used);
        if !update {
            for (name, entry) in self.snapshot.entries {
                if entry.used {
                    entry.append(&mut self.pending, name);
                }
            }
        }
        self.pending.extend_from_slice(&self.declarations);
        self.pending
            .extend((self.declarations.len() as u64).to_le_bytes());
        let sum = checksum(&self.pending[self.header_len..]);
        self.pending.extend(sum.to_le_bytes());
        if update {
            self.path.set_extension("changes");
            self.pending
                .extend_from_slice(&self.base[self.base.len() - 8..]);
        }
        Some((self.path, self.pending))
    }
}

#[test]
fn only_matching_updates_load_the_payload() {
    use std::io::Write;

    let path = std::env::temp_dir().join(format!("kqcc-{}.changes", std::process::id()));
    let mut file = fs::File::create_new(&path).unwrap();
    file.write_all(b"payload").unwrap();
    let mut changes = Vec::new();
    read_changes(&path, b"snapshot", &mut changes).unwrap();
    assert!(changes.is_empty());

    file.write_all(b"snapshot").unwrap();
    read_changes(&path, b"new-base", &mut changes).unwrap();
    assert!(changes.is_empty());
    read_changes(&path, b"snapshot", &mut changes).unwrap();
    assert_eq!(changes, b"payload");
    fs::remove_file(path).unwrap();
}
