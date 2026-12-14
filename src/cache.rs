//! Validation and atomic writes for the function and system header caches.

use crate::{InputFiles, Mode};
use std::fs;
use std::hash::{DefaultHasher, Hasher};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::Path;

pub fn checksum(bytes: &[u8]) -> u64 {
    let mut hash = DefaultHasher::new();
    hash.write(bytes);
    hash.finish()
}

// The key encoding is private to this compiler build, including Rust's
// derived Hash implementations. Invalidate it on replacement or rebuild.
pub fn header(magic: &[u8]) -> io::Result<Vec<u8>> {
    let exe = fs::metadata("/proc/self/exe")?;
    let mut bytes = magic.to_vec();
    bytes.extend(exe.dev().to_le_bytes());
    bytes.extend(exe.ino().to_le_bytes());
    bytes.extend(exe.ctime().to_le_bytes());
    bytes.extend(exe.ctime_nsec().to_le_bytes());
    bytes.extend(exe.len().to_le_bytes());
    Ok(bytes)
}

pub fn write(inputs: &InputFiles, kind: &str, path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path.parent().expect("cache file has a directory"))
        .and_then(|()| crate::write_output(inputs, path, bytes, Mode::Object))
        .map_err(|e| {
            format!(
                "kqcc: error: cannot write {kind} cache '{}': {e}",
                path.display()
            )
        })
}
