//! Tables for spellings and other short keys. The hash is fast and has no
//! random state. A source file built to make it collide would only slow
//! down its own compilation.
use std::hash::{BuildHasherDefault, Hasher};

type Fast = BuildHasherDefault<Mix>;
pub type HashMap<K, V> = std::collections::HashMap<K, V, Fast>;
pub type HashSet<K> = std::collections::HashSet<K, Fast>;

#[inline]
pub fn bytes(bytes: &[u8]) -> u64 {
    let mut hash = Mix::default();
    hash.write(bytes);
    hash.finish()
}

#[derive(Default)]
pub struct Mix(u64);

impl Mix {
    #[inline]
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for Mix {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let long = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let word = |at: usize| u64::from(u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()));
        let len = bytes.len();
        // The last read may overlap an earlier one, so add the length.
        if len >= 8 {
            let mut at = 0;
            while at + 8 < len {
                self.add(long(at));
                at += 8;
            }
            self.add(long(len - 8));
        } else if len >= 4 {
            self.add(word(0) | word(len - 4) << 32);
        } else if len > 0 {
            let [a, b, c] = [bytes[0], bytes[len / 2], bytes[len - 1]].map(u64::from);
            self.add(a | b << 8 | c << 16);
        }
        self.add(len as u64);
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.add(value.into());
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.add(value.into());
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }

    // The table takes its bucket from the low bits and its tag from the
    // high ones. A multiplication alone leaves the low bits weak.
    #[inline]
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 32
    }
}
