//! Numeric literal types and values for the LP64 target.

use super::{Expr, Ty, Width, integer_literal};

// At most nine decimal digits always fit in a signed int. A leading
// zero on a longer spelling still needs the octal or floating rules.
#[inline]
pub(super) fn small_decimal(bytes: &[u8]) -> Option<i32> {
    if bytes.len() > 9 || bytes.len() > 1 && bytes[0] == b'0' || bytes.is_empty() {
        return None;
    }
    let mut value = 0;
    for &byte in bytes {
        let digit = byte.wrapping_sub(b'0');
        if digit > 9 {
            return None;
        }
        value = value * 10 + i32::from(digit);
    }
    Some(value)
}

pub(super) fn literal(text: &str) -> Result<(Expr, Ty), String> {
    // A leading zero on a longer spelling requires the octal,
    // hexadecimal or floating rules.
    if text.len() == 1 || !text.starts_with('0') {
        if let Ok(value) = text.parse::<i32>() {
            return Ok((Expr::Int(value), Ty::INT));
        }
    }

    let hex = text.starts_with("0x") || text.starts_with("0X");
    let exponent = if hex { ['p', 'P'] } else { ['e', 'E'] };
    if text.contains('.') || text.contains(exponent) {
        return floating(text, hex);
    }

    let (value, suffix) = integer_literal(text)?;
    let unsigned = suffix.contains(['u', 'U']);
    let longs = suffix.len() - usize::from(unsigned);
    // Only octal and hexadecimal literals can acquire an unsigned type
    // without an explicit U. Try each permitted rank in order (C11 6.4.4.1).
    let may_use_unsigned = unsigned || text.starts_with('0');
    if longs == 0 {
        if !unsigned && value <= i32::MAX as u64 {
            return Ok((Expr::Int(value as i32), Ty::INT));
        }
        if may_use_unsigned && value <= u32::MAX as u64 {
            return Ok((Expr::Number(value, Width::UInt), Ty::UINT));
        }
    }
    if !unsigned && value <= i64::MAX as u64 {
        let ty = if longs == 2 { Ty::LLONG } else { Ty::LONG };
        Ok((Expr::Number(value, Width::Long), ty))
    } else if may_use_unsigned {
        let ty = if longs == 2 { Ty::ULLONG } else { Ty::ULONG };
        Ok((Expr::Number(value, Width::ULong), ty))
    } else {
        Err("integer constant is too large".to_string())
    }
}

fn floating(text: &str, hex: bool) -> Result<(Expr, Ty), String> {
    if text.ends_with(['l', 'L']) {
        let body = &text[..text.len() - 1];
        return crate::extended::parse(body, hex)
            .map(|n| (Expr::Extended(n), Ty::LONG_DOUBLE))
            .ok_or_else(|| format!("invalid floating constant '{text}'"));
    }
    let single = text.ends_with(['f', 'F']);
    let body = &text[..text.len() - usize::from(single)];
    let (width, ty, fraction, bias) = if single {
        (Width::Float, Ty::FLOAT, 23, 127)
    } else {
        (Width::Double, Ty::DOUBLE, 52, 1023)
    };
    let bits = if hex {
        hex_float(&body[2..], fraction, bias)
    } else if single {
        body.parse::<f32>().ok().map(|n| u64::from(n.to_bits()))
    } else {
        body.parse::<f64>().ok().map(f64::to_bits)
    }
    .ok_or_else(|| format!("invalid floating constant '{text}'"))?;
    // Decimal conversion rounds to IEEE infinity on overflow. glibc's
    // <math.h> relies on this for HUGE_VAL and HUGE_VALF (1e10000).
    if hex && bits >> fraction > (2 * bias) as u64 {
        return Err("floating constant is too large".to_string());
    }
    Ok((Expr::Number(bits, width), ty))
}

/// Encode a hexadecimal significand and binary exponent directly. Going
/// through f64 would round some float literals twice, even for normal values.
fn hex_float(text: &str, fraction: i64, bias: i64) -> Option<u64> {
    let (mantissa, power) = text.split_once(['p', 'P'])?;
    let (whole, part) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = power.strip_prefix(['+', '-']).unwrap_or(power);
    if (whole.is_empty() && part.is_empty())
        || digits.is_empty()
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mut exponent = digits.parse::<i64>().unwrap_or(i64::MAX);
    if power.starts_with('-') {
        exponent = -exponent;
    }

    // Keep at least 61 leading bits and a sticky bit for all discarded
    // digits. Together these distinguish an exact tie from a round up.
    let mut significand = 0u64;
    let mut sticky = false;
    let mut scale = -4 * part.len() as i64;
    for c in whole.bytes().chain(part.bytes()) {
        let digit = char::from(c).to_digit(16)?;
        if significand <= u64::MAX >> 4 {
            significand = (significand << 4) | u64::from(digit);
        } else {
            sticky |= digit != 0;
            scale += 4;
        }
    }
    if significand == 0 {
        return Some(0);
    }
    let leading = significand.leading_zeros();
    exponent = exponent.saturating_add(scale + 63 - i64::from(leading));
    let min = 1 - bias;
    if exponent < min - fraction - 1 {
        return Some(0);
    }
    if exponent > bias {
        return Some(((2 * bias + 1) as u64) << fraction);
    }

    // Subnormals have fewer significant bits. Round to nearest, ties to
    // even, allowing a carry into the exponent (including at the boundary
    // between the largest subnormal and the smallest normal).
    let shift = 63 - fraction + (min - exponent).max(0);
    let aligned = u128::from(significand << leading);
    let mut rounded = (aligned >> shift) as u64;
    let half = 1u128 << (shift - 1);
    let remainder = aligned & (2 * half - 1);
    if remainder > half || (remainder == half && (sticky || rounded & 1 != 0)) {
        rounded += 1;
    }
    Some((((exponent - min).max(0) as u64) << fraction) + rounded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_constants() {
        for (text, expected) in [
            ("0", 0),
            ("42", 42),
            ("0x2A", 42),
            ("0X2a", 42),
            ("052", 42),
            ("2147483647", i32::MAX),
            ("0x7fffffff", i32::MAX),
        ] {
            assert!(matches!(literal(text), Ok((Expr::Int(n), Ty::INT)) if n == expected));
        }
        for (text, expected, ty) in [
            ("2147483648", 2147483648, Ty::LONG),
            ("0xFFFFFFFF", 0xffffffff, Ty::UINT),
            ("42u", 42, Ty::UINT),
            ("42ULL", 42, Ty::ULLONG),
            ("0x8000000000000000L", 1 << 63, Ty::ULONG),
            ("9223372036854775807ll", i64::MAX as u64, Ty::LLONG),
            ("18446744073709551615u", u64::MAX, Ty::ULONG),
        ] {
            assert!(
                matches!(literal(text), Ok((Expr::Number(n, _), t)) if n == expected && t == ty)
            );
        }
        for text in [
            "18446744073709551616",
            "9223372036854775808",
            "09",
            "0x",
            "12ab",
            "1_000",
            "42lL",
            "42uu",
        ] {
            assert!(literal(text).is_err(), "{text}");
        }
    }

    #[test]
    fn hexadecimal_rounding() {
        for (text, expected) in [
            ("0x1p-1075", 0),
            ("0x1.0000000000000000000001p-1075", 1),
            ("0x1.fffffffffffffp-1023", f64::MIN_POSITIVE.to_bits()),
            ("0x1.fffffffffffffp1023", f64::MAX.to_bits()),
            ("0x1.000001p0f", 0x3f800000),
            ("0x1.0000010000000000001p0f", 0x3f800001),
            ("0X.FFFFFFP-126F", 0x800000),
        ] {
            assert!(
                matches!(literal(text), Ok((Expr::Number(n, _), _)) if n == expected),
                "{text}"
            );
        }
        for text in [
            "0x1.fffffffffffff8p1023",
            "0x.p1",
            "0x1.8",
            "0x1p+",
            "1.0ff",
            "1e-",
        ] {
            assert!(literal(text).is_err(), "{text}");
        }
    }
}
