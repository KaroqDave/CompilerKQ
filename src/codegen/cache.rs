//! Persist a base snapshot per source and a smaller file of recent edits.
//! Local jumps are already patched in cached code. Calls and absolute
//! addresses still need the current translation unit's symbols.

use crate::hash::HashMap;
use std::hash::Hasher;
use std::io::Read;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::{fs, io};

use super::edits::Edits;
use super::{Ast, Codegen, DataRef, ExprId, FuncId, Function};
use crate::cache::{checksum, header};
use crate::diag::Error;
use crate::lexer::{Lexer, Token};
use crate::stats::Metric;

const MAGIC: &[u8] = b"kqcc\x06";

// An update whose declarations match the base stores this length only.
const SAME: u64 = u64::MAX;

const NEGLIGIBLE: usize = 64;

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

// A full hit has no expression tree. Resolve every named reference
// against the current translation unit before consuming the body.
pub struct Cached<'a> {
    pub literals: &'a [u8],
    code: &'a [u8],
    called: Vec<FuncId>,
    relocations: Vec<(usize, DataRef, bool)>,
}

impl Cached<'_> {
    pub fn called(&self) -> impl Iterator<Item = FuncId> + '_ {
        self.called.iter().copied()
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

    fn resolve(
        &self,
        mut resolve: impl FnMut(u32) -> Option<DataRef>,
        mut bind: impl FnMut(usize, DataRef, bool),
    ) -> Option<()> {
        let mut bytes = self.fixups;
        while !bytes.is_empty() {
            let (at, rest) = bytes.split_first_chunk()?;
            let at = u64::from_le_bytes(*at) as usize;
            let (index, rest) = rest.split_first_chunk()?;
            let (&kind, rest) = rest.split_first()?;
            bytes = rest;
            let target = resolve(u32::from_le_bytes(*index))?;
            match (kind, target) {
                (0, DataRef::Thread(_)) if self.code.get(at..)?.starts_with(&[0; 4]) => (),
                (0, _) if self.code.get(at..)?.starts_with(&[0; 8]) => (),
                (1, DataRef::Function(_)) if self.code.get(at..)?.starts_with(&[0; 4]) => (),
                _ => return None,
            }
            bind(at, target, kind == 1);
        }
        Some(())
    }

    fn cached(&self, lookup: &impl Fn(bool, &str) -> Option<DataRef>) -> Option<Cached<'a>> {
        let mut cached = Cached {
            literals: &[],
            code: self.code,
            called: Vec::new(),
            relocations: Vec::new(),
        };
        let mut names = self.called;
        while !names.is_empty() {
            let name = std::str::from_utf8(read_slice(&mut names)?).ok()?;
            let DataRef::Function(id) = lookup(true, name)? else {
                return None;
            };
            cached.called.push(id);
        }
        let mut targets = self.targets;
        self.resolve(
            |_| {
                let (&tag, rest) = targets.split_first()?;
                targets = rest;
                match tag {
                    0 | 1 => {
                        let (value, rest) = targets.split_first_chunk()?;
                        targets = rest;
                        let n = u32::from_le_bytes(*value);
                        Some(if tag == 0 {
                            DataRef::Bytes(n)
                        } else {
                            DataRef::Zero(n)
                        })
                    }
                    2..=4 => lookup(
                        tag == 3,
                        std::str::from_utf8(read_slice(&mut targets)?).ok()?,
                    )
                    .filter(|target| matches!(target, DataRef::Thread(_)) == (tag == 4)),
                    _ => None,
                }
            },
            |at, target, call| cached.relocations.push((at, target, call)),
        )?;
        targets.is_empty().then_some(cached)
    }
}

#[derive(Default)]
struct Snapshot<'a> {
    entries: HashMap<&'a [u8], Entry<'a>>,
    declarations: &'a [u8],
    mismatch: bool,
    cursor: usize,
    edits: Edits<'a>,
}

impl<'a> Snapshot<'a> {
    // A literal record follows the signature of the function that
    // appended it. Only restore it at the original absolute data offset.
    fn literals(&self, offset: usize) -> Option<&'a [u8]> {
        let mut tail = &self.declarations[self.cursor..];
        let Some(record) = read_slice(&mut tail).and_then(|b| b.strip_prefix(&[2])) else {
            return Some(&[]);
        };
        record.strip_prefix(&offset.to_le_bytes())
    }

    fn compare(&mut self, current: &[u8]) {
        if self.mismatch {
            return;
        }
        let mut old = &self.declarations[self.cursor..];
        let Some(previous) = read_slice(&mut old) else {
            self.mismatch = true;
            return;
        };
        let mut history = &self.declarations[..self.cursor];
        self.cursor = self.declarations.len() - old.len();
        if self.edits.is_empty() {
            if previous == current {
                return;
            }
            // Index the shared history only once an edit needs it.
            while !history.is_empty() {
                let record = read_slice(&mut history);
                if record.and_then(|r| self.edits.retain(r)).is_none() {
                    self.mismatch = true;
                    return;
                }
            }
        }
        self.mismatch = self.edits.compare(previous, current).is_none();
    }
}

/// Whether this compiler wrote a snapshot.
pub fn current_cache(bytes: &[u8]) -> bool {
    header(MAGIC).is_ok_and(|header| bytes.starts_with(&header))
}

pub struct Cache<'a> {
    pub trace: Option<crate::ripple::Trace>,
    /// Warnings depend on more than the code, such as on source positions.
    /// Read every body again, then reuse only its code.
    pub parse_bodies: bool,
    path: PathBuf,
    snapshot: Snapshot<'a>,
    changes: Snapshot<'a>,
    key: Key,
    pending: Vec<u8>,
    base: &'a [u8],
    header_len: usize,
    declarations: Vec<u8>,
    prefix: usize,
    source_start: usize,
    starts: Vec<usize>,
    body: Vec<u8>,
    called: Vec<u8>,
    targets: Vec<u8>,
}

pub(super) fn read_slice<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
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
// Return whether there is an update at all.
fn read_changes(path: &Path, base_sum: &[u8], changes: &mut Vec<u8>) -> io::Result<bool> {
    let file = match fs::File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        file => file?,
    };
    let Some(len) = file.metadata()?.len().checked_sub(8) else {
        return Ok(true);
    };
    let mut sum = [0; 8];
    file.read_exact_at(&mut sum, len)?;
    if sum == base_sum {
        file.take(len).read_to_end(changes)?;
    }
    Ok(true)
}

fn decode<'a>(bytes: &'a [u8], header: &[u8], base: &'a [u8]) -> Option<Snapshot<'a>> {
    let (mut bytes, sum) = bytes.strip_prefix(header)?.split_last_chunk()?;
    if checksum(bytes) != u64::from_le_bytes(*sum) {
        return None;
    }
    let (payload, len) = bytes.split_last_chunk()?;
    let declarations;
    (bytes, declarations) = match u64::from_le_bytes(*len) {
        SAME => (payload, base),
        len => payload.split_at(payload.len().checked_sub(len as usize)?),
    };
    let mut entries = HashMap::default();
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
        if code.is_empty() || prefix > declarations.len() {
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
        cursor: 0,
        edits: Edits::default(),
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
        let found = crate::cache::read(&path)?;
        let present = found.is_some();
        *base = found.unwrap_or_default();
        drop(read);
        let unpack = |bytes, base| {
            Metric::CacheDecode.time(|| {
                decode(bytes, &pending, base).unwrap_or_else(|| {
                    Metric::SnapshotInvalid.add(1);
                    Snapshot::default()
                })
            })
        };
        let snapshot = if present {
            unpack(base, &[])
        } else {
            Snapshot::default()
        };
        let read = Metric::CacheRead.start();
        let update = path.with_extension("changes");
        let updated = !snapshot.entries.is_empty()
            && read_changes(&update, &base[base.len() - 8..], changes)?;
        drop(read);
        let changes = if updated {
            unpack(changes, snapshot.declarations)
        } else {
            Snapshot::default()
        };
        let declarations = Vec::with_capacity(snapshot.declarations.len() + 1024);
        Ok(Self {
            trace: None,
            parse_bodies: false,
            path,
            snapshot,
            changes,
            declarations,
            prefix: 0,
            source_start: 0,
            starts: Vec::new(),
            body: Vec::new(),
            called: Vec::new(),
            targets: Vec::new(),
            key: Key::default(),
            base,
            header_len: pending.len(),
            pending,
        })
    }

    pub fn declaration(&mut self, lexer: &mut Lexer, token: Token) {
        if let Some(trace) = &self.trace {
            trace.borrow_mut().declaration(token.start);
        }
        self.starts
            .push(lexer.declaration_start(token, self.source_start));
    }

    // Compare the entire visible declaration history once, in order.
    // Lengths distinguish an omitted body from a literal concatenation.
    fn context(&mut self, lexer: &mut Lexer, stateful: bool) {
        let start = self.declarations.len();
        self.declarations.extend([0; 8]);
        self.declarations.push(u8::from(stateful));
        self.declarations
            .extend(((self.starts.len() * 8) as u64).to_le_bytes());
        for pos in self.starts.drain(..) {
            self.declarations.extend(pos.to_le_bytes());
        }
        lexer.save_input(&mut self.source_start, &mut self.declarations);
        self.compare_chunk(start);
    }

    // Ordinary string literals have no name or pointer fixups. Their exact
    // bytes, including terminators, are the only effect on later functions.
    fn literals(&mut self, offset: usize, bytes: &[u8]) {
        if !bytes.is_empty() {
            let start = self.declarations.len();
            self.declarations.extend([0; 8]);
            self.declarations.push(2);
            self.declarations.extend(offset.to_le_bytes());
            self.declarations.extend_from_slice(bytes);
            self.compare_chunk(start);
        }
    }

    fn compare_chunk(&mut self, start: usize) {
        let len = (self.declarations.len() - start - 8) as u64;
        self.declarations[start..start + 8].copy_from_slice(&len.to_le_bytes());
        let chunk = &self.declarations[start + 8..];
        self.snapshot.compare(chunk);
        self.changes.compare(chunk);
    }

    pub fn begin_body(
        &mut self,
        lexer: &mut Lexer,
        name: &str,
        offset: usize,
        lookup: impl Fn(bool, &str) -> Option<DataRef>,
    ) -> Result<Option<Cached<'a>>, Error> {
        self.context(lexer, false);
        if self.parse_bodies {
            return Ok(None);
        }
        // Count one reason only after both the update and the base fail.
        let mut miss = Metric::BodyMissing;
        let mut hit = None;
        for snapshot in [&mut self.changes, &mut self.snapshot] {
            let literals = snapshot.literals(offset);
            let Some(entry) = snapshot.entries.get_mut(name.as_bytes()) else {
                continue;
            };
            if entry.body.is_empty() {
                miss = Metric::BodyStateful;
                continue;
            }
            if snapshot.mismatch
                || entry.prefix != snapshot.cursor
                || snapshot.edits.changed(name.as_bytes())
                || snapshot.edits.referenced(entry.body)
            {
                miss = Metric::BodyContext;
                continue;
            }
            miss = Metric::BodyInvalid;
            let Some(literals) = literals else {
                continue;
            };
            let Some(mut cached) = entry.cached(&lookup) else {
                continue;
            };
            if lexer.skip_body(&mut self.source_start, entry.body)? {
                if let Some(trace) = &self.trace {
                    trace.borrow_mut().skipped(name);
                }
                if !snapshot.edits.is_empty() {
                    Metric::Capsules.add(1);
                    entry.prefix = self.declarations.len();
                }
                entry.used = true;
                cached.literals = literals;
                hit = Some(cached);
                break;
            }
            // The stream may now be replaying a matched prefix.
            miss = Metric::BodyChanged;
            break;
        }
        if let Some(cached) = &hit {
            self.literals(offset, cached.literals);
        } else {
            miss.add(1);
        }
        Ok(hit)
    }

    pub fn end_body<'n>(
        &mut self,
        lexer: &mut Lexer,
        literals: Option<(usize, &[u8])>,
        called: impl Iterator<Item = &'n str>,
    ) {
        self.body.clear();
        self.called.clear();
        if let Some((offset, bytes)) = literals {
            lexer.save_input(&mut self.source_start, &mut self.body);
            self.prefix = self.declarations.len();
            self.literals(offset, bytes);
            for name in called {
                append(&mut self.called, name.as_bytes());
            }
        } else {
            self.context(lexer, true);
        }
    }

    pub(super) fn function(
        &mut self,
        out: &mut Codegen,
        func: &Function,
        ast: &Ast,
        parser: &crate::parser::Parser,
    ) {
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
                .resolve(
                    |id| ast.relocation(id),
                    |at, target, call| bind(out, start + at, target, call),
                )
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
            prefix: if self.body.is_empty() { 0 } else { self.prefix },
            called: &self.called,
            targets: &[],
            used: false,
        };
        if !self.body.is_empty() {
            self.targets.clear();
            entry
                .resolve(
                    |id| ast.relocation(id),
                    |_, target, _| match target {
                        DataRef::Bytes(n) | DataRef::Zero(n) => {
                            self.targets
                                .push(u8::from(matches!(target, DataRef::Zero(_))));
                            self.targets.extend(n.to_le_bytes());
                        }
                        DataRef::ThreadBytes(_) | DataRef::Label(_) => {
                            unreachable!("not an operand")
                        }
                        DataRef::Symbol(_) | DataRef::Function(_) | DataRef::Thread(_) => {
                            self.targets.push(match target {
                                DataRef::Function(_) => 3,
                                DataRef::Thread(_) => 4,
                                _ => 2,
                            });
                            append(&mut self.targets, parser.symbol_name(target).as_bytes());
                        }
                    },
                )
                .expect("generated relocation");
            entry.targets = &self.targets;
        }
        entry.append(&mut self.pending, name);
        self.body.clear();
        self.called.clear();
    }

    pub fn finish(mut self) -> Option<(PathBuf, Vec<u8>)> {
        // Writing a file takes longer than compiling a small function again.
        // The snapshot stays valid, so leave it alone until more has changed.
        let new = self.pending.len() - self.header_len;
        if new == 0 || new < self.base.len() / NEGLIGIBLE {
            // No other file records the use of this entry if the build has
            // no object record, as for a direct executable.
            if !self.base.is_empty() {
                crate::cache::usage::touch(&self.path);
            }
            return None;
        }
        // Keep small edits in one separate file. Once it would cover
        // half the base, fold the remaining entries into a new snapshot.
        for (name, entry) in self.changes.entries {
            if entry.used {
                entry.append(&mut self.pending, name);
            }
        }
        let same = self.declarations == self.snapshot.declarations;
        let size = self.pending.len() + if same { 0 } else { self.declarations.len() };
        let update =
            size < self.base.len() / 2 && self.snapshot.entries.values().any(|entry| entry.used);
        if !update {
            for (name, entry) in self.snapshot.entries {
                if entry.used {
                    entry.append(&mut self.pending, name);
                }
            }
        }
        let mut len = self.declarations.len() as u64;
        if update && same {
            len = SAME;
        } else {
            self.pending.extend_from_slice(&self.declarations);
        }
        self.pending.extend(len.to_le_bytes());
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
