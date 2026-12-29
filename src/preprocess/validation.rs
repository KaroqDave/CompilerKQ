//! Predict whole-object reuse without ever supplying a cached object to the
//! driver. Replay the previous lookup requests before preprocessing, then
//! compare the complete record with what this compilation actually saw.

use super::{Options, Search};
use crate::cache::{checksum, header};
use crate::stats::Metric;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

const LOOKUP: u8 = 1;
const HEADER: u8 = 2;
const OUTPUT: u8 = 3;

pub struct Validation {
    path: PathBuf,
    record: RefCell<Vec<u8>>,
    seen: RefCell<HashSet<PathBuf>>,
    candidate: Option<Vec<u8>>,
    pub(super) clock: Cell<bool>,
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u64).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn take<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (len, rest) = input.split_first_chunk()?;
    let (value, rest) = rest.split_at_checked(u64::from_le_bytes(*len) as usize)?;
    *input = rest;
    Some(value)
}

fn path_bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_bytes()
}

// Keep both spellings. The path chosen by the search controls relative
// includes and __FILE__, while #pragma once uses the canonical path.
fn resolution(out: &mut Vec<u8>, found: Option<&(PathBuf, bool)>) {
    if let Some((path, system)) = found {
        out.push(1 + u8::from(*system));
        put(out, path_bytes(path));
        put(
            out,
            path_bytes(&path.canonicalize().unwrap_or_else(|_| path.clone())),
        );
    } else {
        out.push(0);
    }
}

impl Validation {
    pub fn start(dir: &Path, input: &str, src: &[u8], options: &Options) -> Option<Self> {
        let source = fs::canonicalize(input).ok()?;
        let path = dir.join(format!("{:016x}.check", checksum(path_bytes(&source))));
        let mut record = header(b"kqcc-check\x01").ok()?;
        put(&mut record, env!("CARGO_PKG_VERSION").as_bytes());
        put(&mut record, path_bytes(&std::env::current_dir().ok()?));
        put(&mut record, path_bytes(&source));
        put(&mut record, input.as_bytes());
        // Only C-to-object compilations reach here. Linker flags, worker
        // count, stats and output paths do not affect a translation unit.
        for dir in &options.includes {
            record.push(b'I');
            put(&mut record, path_bytes(dir));
        }
        for (define, arg) in &options.definitions {
            record.push(if *define { b'D' } else { b'U' });
            put(&mut record, arg.as_bytes());
        }
        record.push(0);
        put(&mut record, src);
        let candidate = fs::read(&path)
            .ok()
            .filter(|bytes| validate(bytes, &record, options).is_some());
        Some(Self {
            path,
            record: RefCell::new(record),
            seen: RefCell::default(),
            candidate,
            clock: Cell::new(false),
        })
    }

    pub(super) fn lookup(&self, search: &Search<'_>, found: Option<&(PathBuf, bool)>) {
        let mut out = self.record.borrow_mut();
        out.push(LOOKUP);
        put(&mut out, path_bytes(search.path));
        put(&mut out, search.name.as_bytes());
        out.extend([search.quoted as u8, search.system as u8, search.next as u8]);
        resolution(&mut out, found);
    }

    pub(super) fn header(&self, path: &Path, text: &str) {
        if self.seen.borrow_mut().insert(path.to_owned()) {
            let mut out = self.record.borrow_mut();
            out.push(HEADER);
            put(&mut out, path_bytes(path));
            put(&mut out, text.as_bytes());
        }
    }

    pub fn finish(self, object: &[u8], warnings: &[String]) -> Option<(PathBuf, Vec<u8>)> {
        if self.clock.get() {
            Metric::ObjectClock.add(1);
            return None;
        }
        let mut out = self.record.into_inner();
        out.push(OUTPUT);
        put(&mut out, object);
        for warning in warnings {
            put(&mut out, warning.as_bytes());
        }
        out.extend(checksum(&out).to_le_bytes());
        if let Some(previous) = self.candidate {
            if previous == out {
                Metric::ObjectMatch.add(1);
                return None;
            }
            // Never substitute stale bytes, even if a dependency was missed.
            Metric::ObjectMismatch.add(1);
        } else {
            Metric::ObjectMiss.add(1);
        }
        Some((self.path, out))
    }
}

fn validate(bytes: &[u8], prefix: &[u8], options: &Options) -> Option<()> {
    let (data, sum) = bytes.split_last_chunk()?;
    let mut input = data.strip_prefix(prefix)?;
    if checksum(data) != u64::from_le_bytes(*sum) {
        return None;
    }
    let mut current = Vec::new();
    loop {
        let (&kind, rest) = input.split_first()?;
        input = rest;
        match kind {
            LOOKUP => {
                let path = Path::new(OsStr::from_bytes(take(&mut input)?));
                let name = std::str::from_utf8(take(&mut input)?).ok()?;
                let ([quoted, system, next], rest) = input.split_first_chunk()?;
                let search = Search {
                    path,
                    name,
                    quoted: *quoted != 0,
                    system: *system != 0,
                    next: *next != 0,
                };
                current.clear();
                resolution(&mut current, search.resolve(options).as_ref());
                input = rest.strip_prefix(current.as_slice())?;
            }
            HEADER => {
                let path = Path::new(OsStr::from_bytes(take(&mut input)?));
                let expected = take(&mut input)?;
                if !path.is_file() || fs::read(path).ok()? != expected {
                    return None;
                }
            }
            OUTPUT => {
                take(&mut input)?;
                while !input.is_empty() {
                    take(&mut input)?;
                }
                return Some(());
            }
            _ => return None,
        }
    }
}
