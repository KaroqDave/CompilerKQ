//! Persist a base snapshot per source and a smaller file of recent edits.
//! Local jumps are already patched in cached code. Calls and absolute
//! addresses still need the current translation unit's symbols.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hasher};
use std::io::Read;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::{fs, io};

use super::{Ast, Codegen, DataRef, ExprId, Function};
use crate::stats::Metric;

const MAGIC: &[u8] = b"kqcc\x01";

fn checksum(bytes: &[u8]) -> u64 {
    let mut hash = DefaultHasher::new();
    hash.write(bytes);
    hash.finish()
}

// The key encoding is private to this compiler build, including Rust's
// derived Hash implementations. Invalidate it on replacement or rebuild.
fn header() -> io::Result<Vec<u8>> {
    let exe = fs::metadata("/proc/self/exe")?;
    let mut bytes = MAGIC.to_vec();
    bytes.extend(exe.dev().to_le_bytes());
    bytes.extend(exe.ino().to_le_bytes());
    bytes.extend(exe.ctime().to_le_bytes());
    bytes.extend(exe.ctime_nsec().to_le_bytes());
    bytes.extend(exe.len().to_le_bytes());
    Ok(bytes)
}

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
    used: bool,
}

impl Entry<'_> {
    fn append(&self, out: &mut Vec<u8>, name: &[u8]) {
        append(out, name);
        append(out, self.key);
        append(out, self.code);
        append(out, self.fixups);
    }

    fn replay(&self, out: &mut Codegen, ast: &Ast) -> Option<()> {
        let start = out.asm.code.len();
        let mut bytes = self.fixups;
        while !bytes.is_empty() {
            let (at, rest) = bytes.split_first_chunk()?;
            let at = u64::from_le_bytes(*at) as usize;
            let (index, rest) = rest.split_first_chunk()?;
            let (&kind, rest) = rest.split_first()?;
            bytes = rest;
            let target = ast.relocation(u32::from_le_bytes(*index))?;
            match (kind, target) {
                (0, data) if self.code.get(at..)?.starts_with(&[0; 8]) => {
                    out.asm.addresses.push((start + at, data));
                }
                (1, DataRef::Function(id)) if self.code.get(at..)?.starts_with(&[0; 4]) => {
                    out.calls.push((start + at, id));
                }
                _ => return None,
            }
        }
        out.asm.code.extend_from_slice(self.code);
        Some(())
    }
}

pub struct Cache<'a> {
    path: PathBuf,
    entries: HashMap<&'a [u8], Entry<'a>>,
    changes: HashMap<&'a [u8], Entry<'a>>,
    key: Key,
    pending: Vec<u8>,
    base: &'a [u8],
    header_len: usize,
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

fn decode<'a>(bytes: &'a [u8], header: &[u8]) -> Option<HashMap<&'a [u8], Entry<'a>>> {
    let (mut bytes, sum) = bytes.strip_prefix(header)?.split_last_chunk()?;
    if checksum(bytes) != u64::from_le_bytes(*sum) {
        return None;
    }
    let mut entries = HashMap::new();
    while !bytes.is_empty() {
        let name = read_slice(&mut bytes)?;
        let key = read_slice(&mut bytes)?;
        let code = read_slice(&mut bytes)?;
        let fixups = read_slice(&mut bytes)?;
        if code.is_empty() {
            return None;
        }
        entries.insert(
            name,
            Entry {
                key,
                code,
                fixups,
                used: false,
            },
        );
    }
    Some(entries)
}

impl<'a> Cache<'a> {
    pub fn open(dir: &Path, input: &str, buffers: &'a mut [Vec<u8>; 2]) -> io::Result<Self> {
        let source = fs::canonicalize(input)?;
        let id = checksum(source.as_os_str().as_encoded_bytes());
        let path = dir.join(format!("{id:016x}.kqcc"));
        let [base, changes] = buffers;
        let pending = header()?;
        if path.is_file() {
            *base = fs::read(&path)?;
        }
        let entries = decode(base, &pending).unwrap_or_default();
        let update = path.with_extension("changes");
        let changes = if !entries.is_empty() && update.is_file() {
            read_changes(&update, &base[base.len() - 8..], changes)?;
            decode(changes, &pending).unwrap_or_default()
        } else {
            HashMap::new()
        };
        Ok(Self {
            path,
            entries,
            changes,
            key: Key::default(),
            base,
            header_len: pending.len(),
            pending,
        })
    }

    pub(super) fn function(&mut self, out: &mut Codegen, func: &Function, ast: &Ast) {
        let timer = Metric::Cache.start();
        self.key.0.clear();
        ast.code_key(func, &mut self.key);
        let name = func.name.as_bytes();
        let matches = |entry: &&mut Entry<'_>| entry.key == self.key.0;
        if let Some(entry) = self
            .changes
            .get_mut(name)
            .filter(matches)
            .or_else(|| self.entries.get_mut(name).filter(matches))
        {
            let calls = out.calls.len();
            let addresses = out.asm.addresses.len();
            if entry.replay(out, ast).is_some() {
                entry.used = true;
                Metric::Reused.add(1);
                return;
            }
            out.calls.truncate(calls);
            out.asm.addresses.truncate(addresses);
        }

        let recording = out.recording.get_or_insert_default();
        recording.start = out.asm.code.len();
        recording.bytes.clear();
        drop(timer);
        Metric::Codegen.time(|| out.generate(func, ast));
        let _timer = Metric::Cache.start();
        let recording = out.recording.as_ref().unwrap();
        append(&mut self.pending, func.name.as_bytes());
        append(&mut self.pending, &self.key.0);
        append(&mut self.pending, &out.asm.code[recording.start..]);
        append(&mut self.pending, &recording.bytes);
    }

    pub fn finish(mut self) -> Option<(PathBuf, Vec<u8>)> {
        if self.pending.len() == self.header_len {
            return None;
        }
        // Keep small edits in one separate file. Once it would cover
        // half the base, fold the remaining entries into a new snapshot.
        for (name, entry) in self.changes {
            if entry.used {
                entry.append(&mut self.pending, name);
            }
        }
        let update = self.pending.len() < self.base.len() / 2
            && self.entries.values().any(|entry| entry.used);
        if !update {
            for (name, entry) in self.entries {
                if entry.used {
                    entry.append(&mut self.pending, name);
                }
            }
        }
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
