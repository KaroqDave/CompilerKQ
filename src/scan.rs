//! Byte searches shared by the lexer and preprocessor.

use std::arch::x86_64::*;

/// One bit per byte matching any of the needles, low bit first.
fn mask<const N: usize>(chunk: &[u8; 16], needles: &[u8; N]) -> u32 {
    // SAFETY: SSE2 is part of x86-64. The array guarantees 16 readable
    // bytes even for an unaligned load at the end of the file.
    unsafe {
        let v = _mm_loadu_si128(chunk.as_ptr().cast());
        let mut hits = _mm_setzero_si128();
        for &byte in needles {
            hits = _mm_or_si128(hits, _mm_cmpeq_epi8(v, _mm_set1_epi8(byte as i8)));
        }
        _mm_movemask_epi8(hits) as u32
    }
}

/// One bit per space or control character, low bit first.
fn blanks(chunk: &[u8; 16]) -> u32 {
    // SAFETY: SSE2 is part of x86-64 and the array has 16 bytes.
    unsafe {
        let v = _mm_loadu_si128(chunk.as_ptr().cast());
        _mm_movemask_epi8(_mm_cmpeq_epi8(
            _mm_min_epu8(v, _mm_set1_epi8(b' ' as i8)),
            v,
        )) as u32
    }
}

/// Length of the letters, digits and underscores at the start.
#[inline]
pub fn word_len(mut bytes: &[u8]) -> usize {
    let mut pos = 0;
    // Most names fit in one chunk, so this rarely mispredicts their length.
    while let Some(chunk) = bytes.first_chunk::<16>() {
        // SAFETY: SSE2 is part of x86-64 and the array has 16 bytes.
        let word = unsafe {
            let v = _mm_loadu_si128(chunk.as_ptr().cast());
            let within = |v, first: u8, count: u8| {
                let offset = _mm_sub_epi8(v, _mm_set1_epi8(first as i8));
                _mm_cmpeq_epi8(_mm_min_epu8(offset, _mm_set1_epi8(count as i8 - 1)), offset)
            };
            let letter = within(_mm_or_si128(v, _mm_set1_epi8(0x20)), b'a', 26);
            let digit = within(v, b'0', 10);
            let underscore = _mm_cmpeq_epi8(v, _mm_set1_epi8(b'_' as i8));
            _mm_movemask_epi8(_mm_or_si128(_mm_or_si128(letter, digit), underscore)) as u32
        };
        let len = (!word).trailing_zeros() as usize;
        pos += len;
        if len < 16 {
            return pos;
        }
        bytes = &bytes[16..];
    }
    pos + bytes
        .iter()
        .position(|&b| !(b.is_ascii_alphanumeric() || b == b'_'))
        .unwrap_or(bytes.len())
}

/// Length before CR or LF and whether a comment or trigraph could start there.
pub fn physical_line(mut bytes: &[u8]) -> (usize, bool) {
    let mut pos = 0;
    let mut special = false;
    while let Some(chunk) = bytes.first_chunk::<16>() {
        let breaks = mask(chunk, b"\n\r");
        let markers = mask(chunk, b"/?");
        if breaks != 0 {
            return (
                pos + breaks.trailing_zeros() as usize,
                special || markers.trailing_zeros() < breaks.trailing_zeros(),
            );
        }
        special |= markers != 0;
        bytes = &bytes[16..];
        pos += 16;
    }
    for &byte in bytes {
        if matches!(byte, b'\n' | b'\r') {
            break;
        }
        special |= matches!(byte, b'/' | b'?');
        pos += 1;
    }
    (pos, special)
}

/// Starting just after `/*`, count through the first `*/`.
pub fn block_end(mut bytes: &[u8]) -> Option<usize> {
    let mut pos = 0;
    while let Some(chunk) = bytes.first_chunk::<16>() {
        let ends = mask(chunk, b"*") & (mask(chunk, b"/") >> 1);
        if ends != 0 {
            return Some(pos + ends.trailing_zeros() as usize + 2);
        }
        // Keep the last byte in case it starts the delimiter.
        bytes = &bytes[15..];
        pos += 15;
    }
    bytes
        .windows(2)
        .position(|p| p == b"*/")
        .map(|i| pos + i + 2)
}

// Directives, built-ins, digraphs, trigraphs and line splices need preprocessing.
fn trigger(src: &[u8]) -> bool {
    matches!(
        src,
        [b'#', ..]
            | [b'?', b'?', ..]
            | [b'_', b'_' | b'L' | b'P', ..]
            | [b'%', b':' | b'>', ..]
            | [b'<', b':' | b'%', ..]
            | [b':', b'>', ..]
            // Blanks can separate the backslash from the end of the line.
            | [b'\\', ..=b' ', ..]
    )
}

pub fn needs_preprocessing(mut src: &[u8]) -> bool {
    // Look at 16 pairs of bytes at a time. The last one ends in the next
    // chunk. Source code is full of _, < and %, so test both bytes at once.
    while let (Some(first), Some(second)) = (
        src.first_chunk::<16>(),
        src.get(1..).and_then(<[u8]>::first_chunk::<16>),
    ) {
        let hits = mask(first, b"#")
            | mask(first, b"?") & mask(second, b"?")
            | mask(first, b"_") & mask(second, b"_LP")
            | mask(first, b"%") & mask(second, b":>")
            | mask(first, b"<") & mask(second, b":%")
            | mask(first, b":") & mask(second, b">")
            | mask(first, b"\\") & blanks(second);
        if hits != 0 {
            return true;
        }
        src = &src[16..];
    }
    (0..src.len()).any(|i| trigger(&src[i..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_end_at_every_other_byte() {
        for byte in 0..=u8::MAX {
            for at in 0..40 {
                let mut text = [b'a'; 40];
                text[at] = byte;
                let word = byte.is_ascii_alphanumeric() || byte == b'_';
                assert_eq!(word_len(&text), if word { 40 } else { at }, "{byte} {at}");
            }
        }
    }

    #[test]
    fn line_ends_and_slashes_in_either_order() {
        for len in 0..=48 {
            for &newline in b"\n\r" {
                for slash in 0..=len {
                    let mut bytes = vec![b'x'; len];
                    bytes.extend([newline, b'\n', b'/']);
                    if slash < len {
                        bytes[slash] = b'/';
                    }
                    for input in [&bytes[..len], &bytes[..]] {
                        assert_eq!(physical_line(input), (len, slash < len));
                    }
                }
            }
        }
    }

    #[test]
    fn block_comment_delimiter_across_chunks() {
        for i in 0..=48 {
            let mut bytes = vec![b'*'; i];
            bytes.extend_from_slice(b"*/more*/");
            assert_eq!(block_end(&bytes[..i + 1]), None);
            assert_eq!(block_end(&bytes[..i + 2]), Some(i + 2));
            assert_eq!(block_end(&bytes), Some(i + 2));
        }
    }

    #[test]
    fn preprocessing_triggers_at_every_offset() {
        let padding = b"%x<x:x_x\\x".repeat(4);
        for i in 0..=32 {
            let prefix = &padding[padding.len() - i..];
            assert!(!needs_preprocessing(prefix));
            for marker in [
                "#", "??", "__", "_L", "_P", "%:", "<:", "<%", ":>", "%>", "\\\n", "\\\r", "\\ \n",
                "\\\t\n",
            ] {
                let mut bytes = prefix.to_vec();
                bytes.extend_from_slice(marker.as_bytes());
                assert!(needs_preprocessing(&bytes), "{marker:?} at {i}");
                bytes.extend_from_slice(&[b'x'; 16]);
                assert!(needs_preprocessing(&bytes), "{marker:?} at {i}");
            }
        }
    }
}
