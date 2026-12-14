//! Round a positive decimal or hexadecimal literal once, directly to x87.
//! Keep the value as a ratio of integers times a power of two until the
//! last bit, where the exact remainder decides ties.

use super::{BIAS, Extended};
use std::cmp::Ordering;

const MIN: i64 = -16382;
const MAX: i64 = 16383;
const INFINITY: Extended = Extended {
    significand: 1 << 63,
    sign_exp: 0x7fff,
};

pub fn parse(body: &str, hex: bool) -> Option<Extended> {
    let (mantissa, power) = if hex {
        body[2..].split_once(['p', 'P'])?
    } else {
        body.split_once(['e', 'E']).unwrap_or((body, "0"))
    };
    let digits = power.strip_prefix(['+', '-']).unwrap_or(power);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut scale = digits.parse::<i64>().unwrap_or(i64::MAX);
    if power.starts_with('-') {
        scale = -scale;
    }

    let (whole, part) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty() && part.is_empty() {
        return None;
    }
    let radix = if hex { 16u64 } else { 10 };
    let unit = if hex { 4 } else { 1 };
    scale = scale.saturating_sub(part.len() as i64 * unit);
    // A binary rounding midpoint is an integer of at most 65 bits
    // times a power of two no smaller than 2^-16446. Its exact decimal
    // expansion therefore has at most 65 + 16446 significant digits.
    let limit = if hex { 18 } else { 65 + 16446 };
    let mut kept = Vec::new();
    let mut sticky = false;
    for c in whole.bytes().chain(part.bytes()) {
        let digit = char::from(c).to_digit(radix as u32)? as u64;
        if digit == 0 && kept.is_empty() {
            continue;
        }
        if kept.len() < limit {
            kept.push(digit);
        } else {
            sticky |= digit != 0;
            scale = scale.saturating_add(unit);
        }
    }
    if kept.is_empty() {
        return Some(Extended::default());
    }

    // Bound the work even for a million-digit exponent.
    let leading = scale.saturating_add((kept.len() as i64 - 1) * unit);
    let bound = if hex { 17000 } else { 5000 };
    if leading > bound {
        return Some(INFINITY);
    }
    if leading < -bound {
        return Some(Extended::default());
    }
    let mut numerator = Natural(Vec::new());
    let mut denominator = Natural(vec![1]);
    for chunk in kept.chunks(if hex { 15 } else { 19 }) {
        let n = chunk.iter().fold(0, |n, d| n * radix + d);
        numerator.mul_add(radix.pow(chunk.len() as u32), n);
    }
    // 10^scale = 5^scale * 2^scale.
    if !hex {
        let factor = if scale >= 0 {
            &mut numerator
        } else {
            &mut denominator
        };
        let mut count = scale.unsigned_abs() as u32;
        while count != 0 {
            let step = count.min(27);
            factor.mul_add(5u64.pow(step), 0);
            count -= step;
        }
    }
    Some(round(numerator, denominator, scale, sticky))
}

fn round(mut n: Natural, mut d: Natural, mut exponent: i64, sticky: bool) -> Extended {
    // Normalise to 1 <= n/d < 2 without rounding either operand.
    let shift = n.bits() - d.bits();
    d.shift(shift.max(0) as usize);
    n.shift((-shift).max(0) as usize);
    exponent += shift;
    if n.cmp(&d).is_lt() {
        n.mul_add(2, 0);
        exponent -= 1;
    }
    if exponent < MIN - 64 {
        return Extended::default();
    }
    let precision = 64 - (MIN - exponent).max(0);
    let mut significand = 0u128;
    for _ in 0..precision {
        significand <<= 1;
        if !n.cmp(&d).is_lt() {
            n.subtract(&d);
            significand += 1;
        }
        n.mul_add(2, 0);
    }
    // n now holds twice the remainder, including at the subnormal boundary.
    let half = n.cmp(&d);
    if half.is_gt() || half.is_eq() && (sticky || significand & 1 != 0) {
        significand += 1;
    }
    if significand == 1 << 64 {
        significand >>= 1;
        exponent += 1;
    }
    if exponent > MAX {
        return INFINITY;
    }
    let sign_exp = if significand < 1 << 63 {
        0
    } else {
        (exponent.max(MIN) + i64::from(BIAS)) as u16
    };
    Extended {
        significand: significand as u64,
        sign_exp,
    }
}

// Little-endian limbs, with no leading zeroes.
struct Natural(Vec<u64>);

impl Natural {
    fn bits(&self) -> i64 {
        self.0.len() as i64 * 64 - i64::from(self.0.last().unwrap().leading_zeros())
    }

    fn cmp(&self, rhs: &Self) -> Ordering {
        self.0
            .len()
            .cmp(&rhs.0.len())
            .then_with(|| self.0.iter().rev().cmp(rhs.0.iter().rev()))
    }

    fn mul_add(&mut self, factor: u64, add: u64) {
        let mut carry = u128::from(add);
        for limb in &mut self.0 {
            carry += u128::from(*limb) * u128::from(factor);
            *limb = carry as u64;
            carry >>= 64;
        }
        if carry != 0 {
            self.0.push(carry as u64);
        }
    }

    fn shift(&mut self, bits: usize) {
        let words = bits / 64;
        if bits % 64 != 0 {
            self.mul_add(1 << (bits % 64), 0);
        }
        if words > 0 {
            let len = self.0.len();
            self.0.resize(len + words, 0);
            self.0.copy_within(..len, words);
            self.0[..words].fill(0);
        }
    }

    fn subtract(&mut self, rhs: &Self) {
        let mut borrow = 0i128;
        for (i, limb) in self.0.iter_mut().enumerate() {
            let diff = i128::from(*limb) - i128::from(rhs.0.get(i).copied().unwrap_or(0)) - borrow;
            *limb = diff as u64;
            borrow = i128::from(diff < 0);
        }
        debug_assert_eq!(borrow, 0);
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(text: &str) -> (u64, u16) {
        let n = parse(text, text.starts_with("0x")).unwrap();
        (n.significand, n.sign_exp)
    }

    #[test]
    fn halfway_and_sticky_digits() {
        let one = 1u64 << 63;
        let halfway = "1.0000000000000000000542101086242752217003726400434970855712890625";
        assert_eq!(bits(halfway), (one, BIAS));
        assert_eq!(
            bits(&format!("{halfway}{}1", "0".repeat(17000))),
            (one + 1, BIAS)
        );
        assert_eq!(bits("0x1.0000000000000003p0"), (one + 2, BIAS));
        assert_eq!(bits("0x1.ffffffffffffffffp0"), (one, BIAS + 1));
    }

    #[test]
    fn exponent_limits() {
        let one = 1u64 << 63;
        assert_eq!(bits("0x1p-16446"), (0, 0));
        assert_eq!(bits("0x1.0000000000000000000001p-16446"), (1, 0));
        assert_eq!(bits("0x1.fffffffffffffffep-16383"), (one, 1));
        assert_eq!(bits("0x1.fffffffffffffffep16383"), (u64::MAX, 0x7ffe));
        assert_eq!(bits("0x1.ffffffffffffffffp16383"), (one, 0x7fff));
        assert_eq!(bits("1e99999999999999999999999"), (one, 0x7fff));
        assert_eq!(bits("1e-99999999999999999999999"), (0, 0));
    }
}
