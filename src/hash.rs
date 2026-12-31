//! A fast table hash for spellings and other short keys. It has no random
//! state, so never use it where an exact comparison does not follow.
use std::hash::{BuildHasherDefault, Hasher};

pub type Fast = BuildHasherDefault<Mix>;

#[derive(Default)]
pub struct Mix(u64);

impl Mix {
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for Mix {
    fn write(&mut self, bytes: &[u8]) {
        let mut words = bytes.chunks_exact(8);
        for word in &mut words {
            self.add(u64::from_le_bytes(word.try_into().unwrap()));
        }
        let mut last = 0;
        for &byte in words.remainder() {
            last = last << 8 | u64::from(byte);
        }
        self.add(last);
    }

    fn write_u8(&mut self, value: u8) {
        self.add(value.into());
    }

    fn write_u32(&mut self, value: u32) {
        self.add(value.into());
    }

    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }

    // The table takes its bucket from the low bits and its tag from the
    // high ones. A multiplication alone leaves the low bits weak.
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 32
    }
}
