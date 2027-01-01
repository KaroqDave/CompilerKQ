//! Report and limit the size of a cache directory.
//!
//! Every entry can disappear at any time: a missing one only costs a
//! compilation. Other builds may therefore keep using the directory while
//! this code scans it, and two cleanups may run at once. Touch only names
//! that kqcc writes, and never follow a symbolic link.
use crate::InputFiles;
use crate::hash::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const COUNTS: &str = "kqcc-usage";
// Fold the counts once they reach this size.
const MAX_COUNTS: u64 = 64 << 10;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

// Older releases wrote the last two.
const KINDS: [&str; 6] = ["check", "kqcc", "changes", "ripple", "header", "blob"];

struct Entry {
    path: PathBuf,
    kind: usize,
    size: u64,
    id: (u64, u64),
}

/// The files for one source.
struct Group {
    entries: Vec<Entry>,
    size: u64,
    used: SystemTime,
}

#[derive(Default)]
struct Scan {
    groups: Vec<Group>,
    leftovers: Vec<PathBuf>,
    size: u64,
}

fn scan(dir: &Path) -> io::Result<Scan> {
    let now = SystemTime::now();
    let mut scan = Scan::default();
    let mut groups = HashMap::<String, Group>::default();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        // Another process may have removed it since. This doesn't follow links.
        let Ok(info) = item.metadata() else { continue };
        let used = info.modified()?;
        if name.starts_with(".kqcc-") {
            // An interrupted write. A running one is much younger.
            if now.duration_since(used).is_ok_and(|age| age > DAY) {
                scan.leftovers.push(item.path());
            }
            continue;
        }
        let Some((id, kind)) = name.split_once('.') else {
            continue;
        };
        let Some(kind) = KINDS.iter().position(|k| *k == kind) else {
            continue;
        };
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if id.len() != 16 || !id.bytes().all(hex) || !info.is_file() {
            continue;
        }
        let group = groups.entry(id.to_owned()).or_insert(Group {
            entries: Vec::new(),
            size: 0,
            used,
        });
        // Count what the entry takes up on disk.
        let size = info.blocks() * 512;
        group.size += size;
        group.used = group.used.max(used);
        group.entries.push(Entry {
            path: item.path(),
            kind,
            size,
            id: (info.dev(), info.ino()),
        });
        scan.size += size;
    }
    scan.groups.extend(groups.into_values());
    Ok(scan)
}

fn remove(path: &Path) -> io::Result<()> {
    gone(fs::remove_file(path))
}

// Another cleanup may get there first.
fn gone(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

// An entry can't help this compiler if its source is gone or if another
// build of kqcc wrote it.
fn unused(group: &Group) -> bool {
    let start = |kind: usize| {
        let entry = group.entries.iter().find(|e| e.kind == kind)?;
        let mut bytes = Vec::new();
        let file = fs::File::open(&entry.path).ok()?;
        file.take(16 << 10).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    };
    if let Some(bytes) = start(0) {
        return !crate::preprocess::recorded_source(&bytes).is_some_and(Path::is_file);
    }
    // A direct executable has no object record and so no known source.
    !start(1).is_some_and(|bytes| crate::codegen::current_cache(&bytes))
}

/// Remove the entries that were used least recently until the directory
/// fits. Leave some room, so that the next build doesn't clean up again.
pub fn limit(dir: &Path, limit: u64, inputs: &InputFiles) -> io::Result<()> {
    let scan = scan(dir)?;
    shrink(scan, limit, inputs)?;
    fold_counts(dir)
}

fn shrink(mut scan: Scan, limit: u64, inputs: &InputFiles) -> io::Result<()> {
    if scan.size <= limit {
        return Ok(());
    }
    let goal = limit - limit / 10;
    scan.groups.sort_unstable_by_key(|group| group.used);
    for group in &scan.groups {
        if scan.size <= goal {
            break;
        }
        for entry in &group.entries {
            if !inputs.contains(&entry.id) {
                remove(&entry.path)?;
                scan.size -= entry.size;
            }
        }
    }
    Ok(())
}

pub fn clean(dir: &Path, limit: Option<u64>) -> io::Result<()> {
    let mut scan = scan(dir)?;
    let mut kept = Vec::new();
    for group in scan.groups.drain(..) {
        if unused(&group) {
            for entry in &group.entries {
                remove(&entry.path)?;
            }
            scan.size -= group.size;
        } else {
            kept.push(group);
        }
    }
    scan.groups = kept;
    for path in &scan.leftovers {
        // One fallback writes through a private directory.
        if path.is_dir() && !path.is_symlink() {
            remove(&path.join("output"))?;
            gone(fs::remove_dir(path))?;
        } else {
            remove(path)?;
        }
    }
    if let Some(limit) = limit {
        shrink(scan, limit, &InputFiles::default())?;
    }
    fold_counts(dir)
}

pub fn report(dir: &Path, limit: Option<u64>) -> io::Result<String> {
    let scan = scan(dir)?;
    let size = |kinds: &[usize]| -> u64 {
        let entries = scan.groups.iter().flat_map(|g| &g.entries);
        entries
            .filter(|e| kinds.contains(&e.kind))
            .map(|e| e.size)
            .sum()
    };
    let mut out = format!("cache '{}'\n", dir.display());
    let _ = writeln!(out, "  sources: {}", scan.groups.len());
    let _ = write!(out, "  size: {}", megabytes(scan.size));
    if let Some(limit) = limit {
        let _ = write!(out, " of {}", megabytes(limit));
    }
    let _ = writeln!(out, "\n    objects: {}", megabytes(size(&[0])));
    let _ = writeln!(out, "    functions: {}", megabytes(size(&[1, 2])));
    let _ = writeln!(out, "    traces: {}", megabytes(size(&[3])));
    let old = size(&[4, 5]);
    if old > 0 {
        let _ = writeln!(out, "    older releases: {}", megabytes(old));
    }
    let (mut count, mut bytes) = (0, 0);
    for group in scan.groups.iter().filter(|g| unused(g)) {
        count += 1;
        bytes += group.size;
    }
    let _ = writeln!(out, "  unused sources: {count} ({})", megabytes(bytes));
    let (restored, compiled) = counts(&fs::read(dir.join(COUNTS)).unwrap_or_default());
    let _ = writeln!(
        out,
        "  objects restored: {restored} of {}",
        restored + compiled
    );
    Ok(out)
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

fn counts(bytes: &[u8]) -> (u64, u64) {
    let mut total = (0u64, 0u64);
    for line in String::from_utf8_lossy(bytes).lines() {
        if let Some((restored, compiled)) = line.split_once(' ') {
            total.0 = total.0.saturating_add(restored.parse().unwrap_or(0));
            total.1 = total.1.saturating_add(compiled.parse().unwrap_or(0));
        }
    }
    total
}

/// Add one build to the counts. Concurrent short appends don't mix. Losing
/// a count must not fail a build, so ignore errors.
pub fn count(dir: &Path, restored: usize, compiled: usize, inputs: &InputFiles) {
    let file = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .custom_flags(crate::linux::O_NOFOLLOW)
        .open(dir.join(COUNTS));
    if let Ok(mut file) = file {
        let own =
            |info: fs::Metadata| info.is_file() && !inputs.contains(&(info.dev(), info.ino()));
        if file.metadata().is_ok_and(own) {
            let _ = file.write_all(format!("{restored} {compiled}\n").as_bytes());
        }
    }
}

// A build that adds its line between the read and the rename is lost.
fn fold_counts(dir: &Path) -> io::Result<()> {
    let path = dir.join(COUNTS);
    if fs::symlink_metadata(&path).is_ok_and(|info| info.is_file() && info.len() > MAX_COUNTS) {
        // Another cleanup may be replacing it right now.
        let Some(bytes) = crate::cache::read(&path)? else {
            return Ok(());
        };
        let (restored, compiled) = counts(&bytes);
        let line = format!("{restored} {compiled}\n");
        let inputs = InputFiles::default();
        crate::write_output(&inputs, &path, line.as_bytes(), crate::Output::Cache)?;
    }
    Ok(())
}

/// Record that an entry was used, but not on every build.
pub fn touch(path: &Path) {
    let now = SystemTime::now();
    let old = |used: SystemTime| {
        now.duration_since(used)
            .is_ok_and(|age| age > Duration::from_secs(60 * 60))
    };
    if let Ok(file) = fs::File::open(path) {
        if file.metadata().and_then(|i| i.modified()).is_ok_and(old) {
            let _ = file.set_modified(now);
        }
    }
}

/// Parse a size such as `500M` or `2G`, in powers of 1,000.
pub fn size(text: &str) -> Option<u64> {
    let (digits, unit) = match text.as_bytes().last()? {
        b'k' | b'K' => (&text[..text.len() - 1], 1_000),
        b'M' => (&text[..text.len() - 1], 1_000_000),
        b'G' => (&text[..text.len() - 1], 1_000_000_000),
        _ => (text, 1),
    };
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok()?.checked_mul(unit)
}

#[test]
fn sizes_and_counts() {
    assert_eq!(size("500M"), Some(500_000_000));
    assert_eq!(size("2G"), Some(2_000_000_000));
    assert_eq!(size("17"), Some(17));
    for bad in ["", "M", "-1", "+1", "1.5G", "1T", "99999999999G"] {
        assert_eq!(size(bad), None, "{bad}");
    }
    assert_eq!(counts(b"1 2\n30 4\ndamaged\nx 1\n"), (31, 7));
}
