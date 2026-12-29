//! Restore only after replaying every lookup and checking exact input bytes.
//! Verification mode compares the full record after normal compilation.

use super::{Options, Search};
use crate::cache::{checksum, header};
use crate::stats::Metric;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const LOOKUP: u8 = 1;
const HEADER: u8 = 2;
const OUTPUT: u8 = 3;
const ONCE: u8 = 4;
type Reads = HashMap<PathBuf, ((u64, u64), Vec<u8>)>;

pub struct Validation {
    path: PathBuf,
    record: RefCell<Vec<u8>>,
    reads: RefCell<Reads>,
    seen: RefCell<HashSet<PathBuf>>,
    candidate: Option<(Restored, Vec<u8>)>,
    pub(super) clock: Cell<bool>,
}

struct Restored {
    object: Vec<u8>,
    warnings: Vec<String>,
    headers: crate::InputFiles,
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

fn resolution(out: &mut Vec<u8>, found: Option<&(PathBuf, bool)>) {
    if let Some((path, system)) = found {
        out.push(1 + u8::from(*system));
        put(out, path_bytes(path));
    } else {
        out.push(0);
    }
}

impl Validation {
    pub fn trace_path(&self) -> PathBuf {
        self.path.with_extension("ripple")
    }

    pub fn start(dir: &Path, input: &str, src: &[u8], options: &Options) -> Option<Self> {
        let source = fs::canonicalize(input).ok()?;
        let path = dir.join(format!("{:016x}.check", checksum(path_bytes(&source))));
        let mut record = header(b"kqcc-check\x02").ok()?;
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
        let mut reads = Reads::new();
        let candidate = fs::read(&path)
            .ok()
            .and_then(|bytes| Some((validate(&bytes, &record, options, &mut reads)?, bytes)));
        Some(Self {
            path,
            record: RefCell::new(record),
            reads: RefCell::new(reads),
            seen: RefCell::default(),
            candidate,
            clock: Cell::new(false),
        })
    }

    pub fn restore(&mut self, options: &Options, warnings: &mut Vec<String>) -> Option<Vec<u8>> {
        let (hit, _) = self.candidate.take()?;
        // A hit still protects every included file against output and cache writes.
        options.headers.lock().unwrap().extend(hit.headers);
        warnings.extend(hit.warnings);
        Metric::ObjectMatch.add(1);
        Metric::ObjectRestored.add(1);
        Some(hit.object)
    }

    // Only pragma once observes canonical header paths. Preserve the exact
    // queries the preprocessor made, including ones that skipped an alias.
    pub(super) fn once(&self, path: &Path, canonical: &Path) {
        let mut out = self.record.borrow_mut();
        out.push(ONCE);
        put(&mut out, path_bytes(path));
        put(&mut out, path_bytes(canonical));
    }

    pub(super) fn prior_read(&self, path: &Path, options: &Options) -> Option<String> {
        let (id, bytes) = self.reads.borrow_mut().remove(path)?;
        let text = String::from_utf8(bytes).ok()?;
        options.headers.lock().unwrap().insert(id);
        Metric::HeaderReused.add(1);
        Some(text)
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
        if let Some((_, previous)) = self.candidate {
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

fn validate(bytes: &[u8], prefix: &[u8], options: &Options, reads: &mut Reads) -> Option<Restored> {
    let (data, sum) = bytes.split_last_chunk()?;
    let mut input = data.strip_prefix(prefix)?;
    if checksum(data) != u64::from_le_bytes(*sum) {
        return None;
    }
    let mut current = Vec::new();
    let mut headers = crate::InputFiles::new();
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
            ONCE => {
                let path = Path::new(OsStr::from_bytes(take(&mut input)?));
                let canonical = path.canonicalize().unwrap_or_else(|_| path.to_owned());
                if path_bytes(&canonical) != take(&mut input)? {
                    return None;
                }
            }
            HEADER => {
                let path = Path::new(OsStr::from_bytes(take(&mut input)?));
                let expected = take(&mut input)?;
                let mut file = fs::File::open(path).ok()?;
                let info = file.metadata().ok()?;
                if !info.is_file() || info.len() != expected.len() as u64 {
                    return None;
                }
                current.clear();
                file.read_to_end(&mut current).ok()?;
                let id = (info.dev(), info.ino());
                let same = current == expected;
                // The fallback compilation can consume these exact bytes,
                // including a changed header of the same size.
                reads.insert(path.to_owned(), (id, std::mem::take(&mut current)));
                if !same {
                    return None;
                }
                headers.insert(id);
            }
            OUTPUT => {
                let object = take(&mut input)?;
                if !object.starts_with(b"\x7fELF") {
                    return None;
                }
                let mut warnings = Vec::new();
                while !input.is_empty() {
                    warnings.push(std::str::from_utf8(take(&mut input)?).ok()?.to_owned());
                }
                return Some(Restored {
                    object: object.to_vec(),
                    warnings,
                    headers,
                });
            }
            _ => return None,
        }
    }
}
