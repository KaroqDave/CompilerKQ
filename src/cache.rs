//! Validation and atomic writes for the function and object caches.

pub mod usage;

use crate::InputFiles;
use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::Path;

/// Detects damaged files and names cache entries. Entries can hold a
/// megabyte for each source, so take 16 bytes at a time. Two different
/// contents that must not be confused need more than this.
pub fn checksum(bytes: &[u8]) -> u64 {
    const KEYS: [u64; 2] = [0x9e37_79b9_7f4a_7c15, 0xd1b5_4a32_d192_ed03];
    let mix = |state: u64, a: u64, b: u64| {
        let product = u128::from(state ^ a) * u128::from(b ^ KEYS[1]);
        // Keep the operands: a zero factor would lose the other one.
        (product as u64 ^ (product >> 64) as u64)
            .wrapping_add(a.rotate_left(32))
            .wrapping_add(b)
    };
    let word = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().unwrap());
    let mut state = KEYS[0];
    let mut chunks = bytes.chunks_exact(16);
    for chunk in &mut chunks {
        state = mix(state, word(&chunk[..8]), word(&chunk[8..]));
    }
    let mut last = [0; 16];
    last[..chunks.remainder().len()].copy_from_slice(chunks.remainder());
    state = mix(state, word(&last[..8]), word(&last[8..]));
    mix(state, bytes.len() as u64, KEYS[0])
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

/// Read a file that another build or a cleanup can remove at any time.
pub fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn write(inputs: &InputFiles, kind: &str, path: &Path, bytes: &[u8]) -> Result<(), String> {
    let write = || crate::write_output(inputs, path, bytes, crate::Output::Cache);
    write()
        .or_else(|e| {
            // Only the first write has to create the directory.
            if e.kind() != io::ErrorKind::NotFound {
                return Err(e);
            }
            let dir = path.parent().expect("cache file has a directory");
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
            write()
        })
        .map_err(|e| {
            format!(
                "kqcc: error: cannot write {kind} cache '{}': {e}",
                path.display()
            )
        })
}

#[test]
fn checksums_depend_on_every_byte_and_the_length() {
    let mut seen = crate::hash::HashSet::default();
    let mut bytes = vec![0; 67];
    for len in 0..bytes.len() {
        assert!(seen.insert(checksum(&bytes[..len])), "{len}");
    }
    for at in 0..bytes.len() {
        for bit in 0..8 {
            bytes[at] = 1 << bit;
            assert!(seen.insert(checksum(&bytes)), "{at} {bit}");
        }
        bytes[at] = 0;
    }
}
