//! The index of the unwinding tables in .eh_frame, which other linkers write
//! as .eh_frame_hdr. Without it, the cleanup of a cancelled thread and
//! backtraces stop at the first function of the program.

use super::input::{slice, word};
use std::ops::Range;

const HEADER: usize = 12;
const ENTRY: usize = 8;

#[derive(Default)]
pub(super) struct Unwind {
    // Where the record of each function is in the data.
    functions: Vec<usize>,
    /// The first file with functions that the index leaves out.
    pub incomplete: Option<String>,
}

// Each record starts with its length.
fn record(section: &[u8], at: usize) -> Result<&[u8], String> {
    let len = word(slice(section, at as u64, 4)?, 0);
    slice(section, at as u64 + 4, len.into())
}

impl Unwind {
    /// Add an input section that is placed at an offset in the data.
    /// Return whether all of its functions go into the index.
    pub fn add(&mut self, section: &[u8], start: usize) -> Result<bool, String> {
        let mut complete = true;
        let mut at = 0;
        // Neighbouring functions usually share what they have in common.
        let mut checked = (usize::MAX, false);
        while at < section.len() {
            let function = record(section, at)?;
            // An empty record ends a table, but another can follow it.
            let back = match function {
                [] => 0,
                _ => word(slice(function, 0, 4)?, 0) as usize,
            };
            if back != 0 {
                let common = (at + 4).checked_sub(back).ok_or("invalid record")?;
                if checked.0 != common {
                    let known = encoding(record(section, common)?) == Some(0x1b);
                    checked = (common, known);
                }
                if !checked.1 {
                    complete = false;
                // A function without code would hide the next one.
                } else if word(slice(function, 8, 4)?, 0) != 0 {
                    self.functions.push(start + at);
                }
            }
            at += 4 + function.len();
        }
        Ok(complete)
    }

    /// Make room for the index. Its contents depend on all addresses.
    pub fn reserve(&self, data: &mut Vec<u8>) -> Option<Range<usize>> {
        if self.functions.is_empty() {
            return None;
        }
        let start = data.len().next_multiple_of(4);
        let size = HEADER + self.functions.len() * ENTRY + 4;
        data.resize(start + size, 0);
        Some(start..start + size)
    }

    /// Fill the index once the functions have their addresses.
    pub fn write(self, data: &mut [u8], index: Range<usize>) -> Result<(), String> {
        let relative = |at: usize| at as i64 - index.start as i64;
        let mut entries = Vec::with_capacity(self.functions.len());
        for at in self.functions {
            let offset = word(data, at + 8) as i32;
            entries.push((relative(at + 8) + i64::from(offset), relative(at)));
        }
        entries.sort_unstable();
        let index = &mut data[index];
        // Version 1. The table starts are relative to their own place and
        // the entries to the index.
        index[..4].copy_from_slice(&[1, 0x1b, 3, 0x3b]);
        // A search of the index never fails for a function that is in it, so
        // point at an empty table instead of at all records.
        let end = index.len() as u32 - 4;
        index[4..8].copy_from_slice(&(end - 4).to_le_bytes());
        index[8..12].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        let fields = entries.into_iter().flat_map(|(code, at)| [code, at]);
        for (place, value) in index[HEADER..].chunks_exact_mut(4).zip(fields) {
            let value = i32::try_from(value).map_err(|_| "relocation out of range")?;
            place.copy_from_slice(&value.to_le_bytes());
        }
        Ok(())
    }
}

/// How the records of functions store addresses. 0x1b is a 32-bit distance,
/// the choice of gcc and clang.
fn encoding(common: &[u8]) -> Option<u8> {
    let mut fields = common.get(5..)?.split_inclusive(|&b| b == 0);
    let letters = fields.next()?.strip_prefix(b"z")?;
    let mut rest = common.get(6 + letters.len()..)?;
    // Skip the alignments, the return address and the length of what the
    // letters stand for.
    for _ in 0..4 {
        let end = rest.iter().position(|&b| b < 0x80)?;
        rest = &rest[end + 1..];
    }
    for letter in letters {
        let skipped = match letter {
            b'R' => return rest.first().copied(),
            b'L' => 1,
            b'P' => match rest.first()? & 15 {
                2 | 10 => 3,
                3 | 11 => 5,
                0 | 4 | 12 => 9,
                _ => return None,
            },
            b'S' | b'B' => 0,
            _ => return None,
        };
        rest = rest.get(skipped..)?;
    }
    None
}
