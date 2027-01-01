//! Restore an object only while everything the preprocessor observed still
//! holds: which candidate paths are files, and what each header contains.
//! Verification mode compares the full record after normal compilation.

use super::Options;
use super::tape::Text;
use crate::cache::{checksum, header};
use crate::hash::{HashMap, HashSet};
use crate::stats::Metric;
use std::cell::{Cell, RefCell};
use std::ffi::OsStr;
use std::fs;
use std::hash::{DefaultHasher, Hasher};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAGIC: &[u8] = b"kqcc-check\x05";

const ABSENT: u8 = 1;
const PRESENT: u8 = 2;
const HEADER: u8 = 3;
const ONCE: u8 = 4;
const COMPILER: u8 = 5;
const DEPENDENCY: u8 = 6;
const OUTPUT: u8 = 7;

pub(super) type Digest = [u8; 16];

// Two independently seeded hashes. One 64-bit checksum detects damage,
// but identifying contents among many headers needs the wider result.
pub(super) fn digest(text: &[u8]) -> Digest {
    let mut out = [0; 16];
    for (seed, half) in out.chunks_exact_mut(8).enumerate() {
        let mut hash = DefaultHasher::new();
        hash.write_usize(seed);
        hash.write(text);
        half.copy_from_slice(&hash.finish().to_le_bytes());
    }
    out
}

/// Identifies one version of a file without reading it. The kernel sets the
/// change time on every write, and programs cannot set it back.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp([u8; Self::SIZE]);

impl Stamp {
    const SIZE: usize = 40;
    // Written in place of a stamp that must not be trusted.
    pub(super) const NONE: Self = Self([0; Self::SIZE]);

    fn of(info: &fs::Metadata) -> Self {
        let nanos = |secs: i64, nanos: i64| secs.wrapping_mul(1_000_000_000).wrapping_add(nanos);
        let mut out = [0; Self::SIZE];
        for (field, value) in out.chunks_exact_mut(8).zip([
            info.dev(),
            info.ino(),
            info.len(),
            nanos(info.mtime(), info.mtime_nsec()) as u64,
            nanos(info.ctime(), info.ctime_nsec()) as u64,
        ]) {
            field.copy_from_slice(&value.to_le_bytes());
        }
        Self(out)
    }

    // Call before reading the file. A later write must get a different
    // change time, so the last one has to be older than the clock's
    // resolution. That is one second on some ext4 volumes. Remote
    // filesystems can report cached or approximate metadata.
    pub(super) fn trusted(file: &fs::File, info: &fs::Metadata, options: &Options) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs() as i64);
        let settled = info.ctime() < now - 2;
        let local = || {
            let mut devices = options.devices.lock().unwrap();
            *devices
                .entry(info.dev())
                .or_insert_with(|| crate::linux::local_filesystem(file))
        };
        if settled && local() {
            Self::of(info)
        } else {
            Self::NONE
        }
    }
}

// A path that is a regular file, and its contents if they were read.
struct File {
    path: PathBuf,
    header: Option<(Stamp, Digest)>,
}

#[derive(Default)]
struct Facts {
    // Every include search looks here, so avoid hashing path components.
    seen: HashMap<Box<[u8]>, Option<usize>>,
    files: Vec<File>,
    // Everything else, encoded in the order the preprocessor observed it.
    other: Vec<u8>,
    dependencies: HashSet<Box<[u8]>>,
    compiler: bool,
}

// A file's device and inode, and its contents.
type Read = ((u64, u64), Text);

pub struct Validation {
    path: PathBuf,
    prefix: Vec<u8>,
    facts: RefCell<Facts>,
    reads: RefCell<HashMap<PathBuf, Read>>,
    known: HashMap<PathBuf, (Stamp, Digest)>,
    candidate: Option<Restored>,
    pub(super) clock: Cell<bool>,
}

struct Restored {
    object: Vec<u8>,
    warnings: Vec<String>,
    headers: crate::InputFiles,
    dependencies: Vec<PathBuf>,
    record: Vec<u8>,
    // The record's contents without the stamps, which can change alone.
    content: usize,
    refreshed: bool,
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

fn take_path<'a>(input: &mut &'a [u8]) -> Option<&'a Path> {
    take(input).map(|bytes| Path::new(OsStr::from_bytes(bytes)))
}

/// The source of a record that this compiler can use.
pub fn recorded_source(record: &[u8]) -> Option<&Path> {
    let mut input = record.strip_prefix(header(MAGIC).ok()?.as_slice())?;
    take(&mut input)?;
    take(&mut input)?;
    take_path(&mut input)
}

fn path_bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_bytes()
}

impl Validation {
    pub fn trace_path(&self) -> PathBuf {
        self.path.with_extension("ripple")
    }

    pub fn start(dir: &Path, input: &str, src: &[u8], options: &Options) -> Option<Self> {
        let source = fs::canonicalize(input).ok()?;
        let path = dir.join(format!("{:016x}.check", checksum(path_bytes(&source))));
        let mut prefix = header(MAGIC).ok()?;
        put(&mut prefix, env!("CARGO_PKG_VERSION").as_bytes());
        put(&mut prefix, path_bytes(&std::env::current_dir().ok()?));
        put(&mut prefix, path_bytes(&source));
        put(&mut prefix, input.as_bytes());
        // Only C-to-object compilations reach here. Linker flags, worker
        // count, stats and output paths do not affect a translation unit.
        for dir in &options.includes {
            prefix.push(b'I');
            put(&mut prefix, path_bytes(dir));
        }
        for (tag, dirs) in [
            (b'Q', &options.quoted),
            (b'S', &options.system),
            (b'A', &options.after),
        ] {
            for dir in dirs {
                prefix.push(tag);
                put(&mut prefix, path_bytes(dir));
            }
        }
        for name in &options.forced {
            prefix.push(b'F');
            put(&mut prefix, name.as_bytes());
        }
        for (tag, set) in [
            (b'N', options.no_standard_includes),
            (b'T', options.no_trigraphs),
            (b'G', options.gnu),
            // The record lists more headers.
            (b'M', options.system_dependencies),
        ] {
            if set {
                prefix.push(tag);
            }
        }
        for (define, arg) in &options.definitions {
            prefix.push(if *define { b'D' } else { b'U' });
            put(&mut prefix, arg.as_bytes());
        }
        // The record already holds the working directory.
        if options.debug {
            prefix.push(b'g');
        }
        // The record also holds the warnings.
        if let Some(key) = options.warnings.settings().key() {
            prefix.push(b'W');
            put(&mut prefix, &key);
        }
        prefix.push(0);
        put(&mut prefix, src);
        let mut check = Self {
            path,
            prefix,
            facts: RefCell::default(),
            reads: RefCell::default(),
            known: HashMap::default(),
            candidate: None,
            clock: Cell::new(false),
        };
        let record = Metric::ObjectRead.time(|| fs::read(&check.path));
        check.candidate = record
            .ok()
            .and_then(|record| check.validate(record, options));
        Some(check)
    }

    // Also return the record if any stamp can replace a content check.
    pub fn restore(
        &mut self,
        input: &str,
        options: &Options,
        warnings: &mut Vec<String>,
    ) -> Option<Hit> {
        let hit = self.candidate.take()?;
        // A hit still protects every included file against output and cache writes.
        options.inputs.lock().unwrap().extend(hit.headers);
        options.add_dependencies(input, hit.dependencies);
        warnings.extend(hit.warnings);
        crate::cache::usage::touch(&self.path);
        Metric::ObjectMatch.add(1);
        Metric::ObjectRestored.add(1);
        Some(Hit {
            object: hit.object,
            update: hit.refreshed.then(|| (self.path.clone(), hit.record)),
        })
    }

    // Only pragma once observes canonical header paths. Preserve the exact
    // queries the preprocessor made, including ones that skipped an alias.
    pub(super) fn once(&self, path: &Path, canonical: &Path) {
        let out = &mut self.facts.borrow_mut().other;
        out.push(ONCE);
        put(out, path_bytes(path));
        put(out, path_bytes(canonical));
    }

    // Every build records the headers that -MMD lists, in order. A later one
    // can then ask for a dependency file without compiling again.
    pub(super) fn dependency(&self, path: &Path) {
        let facts = &mut *self.facts.borrow_mut();
        if facts.dependencies.insert(path_bytes(path).into()) {
            facts.other.push(DEPENDENCY);
            put(&mut facts.other, path_bytes(path));
        }
    }

    // The search order depends on which gcc version is installed.
    pub(super) fn compiler(&self, dir: &Path) {
        let mut facts = self.facts.borrow_mut();
        if !std::mem::replace(&mut facts.compiler, true) {
            facts.other.push(COMPILER);
            put(&mut facts.other, path_bytes(dir));
        }
    }

    pub(super) fn probe(&self, path: &Path, found: bool) {
        let facts = &mut *self.facts.borrow_mut();
        if facts.seen.contains_key(path_bytes(path)) {
            return;
        }
        let index = found.then_some(facts.files.len());
        if found {
            facts.files.push(File {
                path: path.to_owned(),
                header: None,
            });
        } else {
            facts.other.push(ABSENT);
            put(&mut facts.other, path_bytes(path));
        }
        facts.seen.insert(path_bytes(path).into(), index);
    }

    pub(super) fn prior_read(&self, path: &Path, options: &Options) -> Option<Text> {
        let (id, text) = self.reads.borrow_mut().remove(path)?;
        options.inputs.lock().unwrap().insert(id);
        Metric::HeaderReused.add(1);
        Some(text)
    }

    pub(super) fn header(&self, path: &Path, text: &Text) {
        self.probe(path, true);
        let facts = &mut *self.facts.borrow_mut();
        let Some(Some(index)) = facts.seen.get(path_bytes(path)) else {
            return;
        };
        let file = &mut facts.files[*index];
        if file.header.is_none() {
            let digest = match self.known.get(path) {
                Some((stamp, digest)) if *stamp == text.stamp && *stamp != Stamp::NONE => *digest,
                _ => Metric::ObjectHash.time(|| text.digest()),
            };
            file.header = Some((text.stamp, digest));
        }
    }

    pub fn finish(self, object: &[u8], warnings: &[String]) -> Option<(PathBuf, Vec<u8>)> {
        if self.clock.get() {
            Metric::ObjectClock.add(1);
            return None;
        }
        let facts = self.facts.into_inner();
        let mut out = self.prefix;
        out.reserve(facts.other.len() + object.len() + 128 * facts.files.len());
        out.extend_from_slice(&facts.other);
        let mut stamps = Vec::new();
        for file in &facts.files {
            let Some((stamp, digest)) = &file.header else {
                out.push(PRESENT);
                put(&mut out, path_bytes(&file.path));
                continue;
            };
            out.push(HEADER);
            put(&mut out, path_bytes(&file.path));
            out.extend(digest);
            stamps.extend(stamp.0);
        }
        out.push(OUTPUT);
        put(&mut out, object);
        out.extend((warnings.len() as u64).to_le_bytes());
        for warning in warnings {
            put(&mut out, warning.as_bytes());
        }
        let content = out.len();
        out.extend(stamps);
        out.extend(checksum(&out).to_le_bytes());
        if let Some(previous) = self.candidate {
            if previous.record[..previous.content] == out[..content] {
                Metric::ObjectMatch.add(1);
                return previous.refreshed.then_some((self.path, out));
            }
            // Never substitute stale bytes, even if a dependency was missed.
            Metric::ObjectMismatch.add(1);
        } else {
            Metric::ObjectMiss.add(1);
        }
        Some((self.path, out))
    }

    fn validate(&mut self, mut record: Vec<u8>, options: &Options) -> Option<Restored> {
        let (data, sum) = record.split_last_chunk()?;
        let end = data.len();
        let mut input = data.strip_prefix(self.prefix.as_slice())?;
        if Metric::ObjectHash.time(|| checksum(data)) != u64::from_le_bytes(*sum) {
            return None;
        }
        // Read the whole list even after a change. A header that kept its
        // stamp keeps its digest in the replacement record.
        let mut valid = true;
        let mut files = Vec::new();
        let mut probes = Vec::new();
        let mut dependencies = Vec::new();
        let object = loop {
            let (&kind, rest) = input.split_first()?;
            input = rest;
            match kind {
                ABSENT | PRESENT => {
                    let path = take_path(&mut input)?;
                    probes.push((path, kind == PRESENT));
                }
                COMPILER => {
                    let dir = take_path(&mut input)?;
                    valid = valid && Metric::ObjectLookup.time(super::compiler_dir) == dir;
                }
                ONCE => {
                    let path = take_path(&mut input)?;
                    let expected = take_path(&mut input)?;
                    valid = valid
                        && path.canonicalize().unwrap_or_else(|_| path.to_owned()) == expected;
                }
                HEADER => {
                    let path = take_path(&mut input)?;
                    let (digest, rest) = input.split_first_chunk::<16>()?;
                    input = rest;
                    files.push((path, *digest));
                }
                DEPENDENCY => dependencies.push(take_path(&mut input)?.to_owned()),
                OUTPUT => break take(&mut input)?,
                _ => return None,
            }
        };
        if !object.starts_with(b"\x7fELF") {
            return None;
        }
        let (count, rest) = input.split_first_chunk()?;
        input = rest;
        let mut warnings = Vec::new();
        for _ in 0..u64::from_le_bytes(*count) {
            warnings.push(std::str::from_utf8(take(&mut input)?).ok()?.to_owned());
        }
        if input.len() != files.len() * Stamp::SIZE {
            return None;
        }
        let stamps = input.chunks_exact(Stamp::SIZE);
        let content = end - input.len();
        let mut headers = crate::InputFiles::default();
        let mut updates = Vec::new();
        for (i, (&(path, digest), stamp)) in files.iter().zip(stamps).enumerate() {
            let stamp = Stamp(stamp.try_into().ok()?);
            self.known.insert(path.to_owned(), (stamp, digest));
            if !valid {
                continue;
            }
            let _timer = Metric::ObjectHeaders.start();
            let Ok(info) = fs::metadata(path) else {
                valid = false;
                continue;
            };
            if !info.is_file() {
                valid = false;
                continue;
            }
            let id = (info.dev(), info.ino());
            if stamp == Stamp::NONE || stamp != Stamp::of(&info) {
                Metric::HeaderReread.add(1);
                let Some((id, text)) = read(path, options) else {
                    valid = false;
                    continue;
                };
                valid = text.digest() == digest;
                if text.stamp != stamp {
                    updates.push((content + i * Stamp::SIZE, text.stamp));
                }
                // The fallback compilation can consume these exact bytes.
                self.reads.get_mut().insert(path.to_owned(), (id, text));
            }
            headers.insert(id);
        }
        // Check these last. An edited header is a more common reason to
        // compile again than a file that appeared or disappeared.
        if !valid
            || !Metric::ObjectLookup.time(|| probes.iter().all(|&(p, found)| p.is_file() == found))
        {
            return None;
        }
        let object = object.to_vec();
        if !updates.is_empty() {
            for (at, stamp) in &updates {
                record[*at..at + Stamp::SIZE].copy_from_slice(&stamp.0);
            }
            let sum = checksum(&record[..end]);
            record[end..].copy_from_slice(&sum.to_le_bytes());
        }
        Some(Restored {
            object,
            warnings,
            headers,
            dependencies,
            record,
            content,
            refreshed: !updates.is_empty(),
        })
    }
}

pub struct Hit {
    pub object: Vec<u8>,
    pub update: Option<(PathBuf, Vec<u8>)>,
}

fn read(path: &Path, options: &Options) -> Option<Read> {
    let file = fs::File::open(path).ok()?;
    let info = file.metadata().ok()?;
    if !info.is_file() {
        return None;
    }
    let stamp = Stamp::trusted(&file, &info, options);
    let text = String::from_utf8(super::tape::contents(file, info.len()).ok()?).ok()?;
    Some(((info.dev(), info.ino()), Text::new(text, stamp)))
}
