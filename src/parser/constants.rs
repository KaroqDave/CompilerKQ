//! Fixed array bounds and static scalar initializers. Object and function
//! addresses stay symbolic until the writer lays out the code and data.

use super::*;

#[derive(Clone, Copy)]
enum Value {
    // i128 holds both signed and unsigned 64-bit operands without loss.
    Integer(i128),
    Floating(f64),
    Extended(crate::extended::Extended),
    // An absent symbol denotes an absolute address, including null.
    Address(Option<DataRef>, i64),
}

impl Value {
    fn truth(self) -> bool {
        match self {
            Self::Integer(n) => n != 0,
            Self::Floating(n) => n != 0.0,
            Self::Extended(n) => n.significand != 0,
            Self::Address(symbol, offset) => symbol.is_some() || offset != 0,
        }
    }

    fn boolean(b: bool) -> Self {
        Self::Integer(i128::from(b))
    }

    fn cast(self, width: Width) -> Option<Self> {
        use Value::*;
        if width == Width::Bool {
            return Some(Self::boolean(self.truth()));
        }
        if width == Width::LongDouble {
            return Some(Extended(match self {
                Integer(n) => crate::extended::Extended::from_integer(n),
                Floating(n) => crate::extended::Extended::from_double(n),
                Extended(n) => n,
                Address(..) => return None,
            }));
        }
        if width.floating() {
            let n = match (self, width) {
                (Integer(n), Width::Float) => f64::from(n as f32),
                (Integer(n), _) => n as f64,
                (Floating(n), Width::Float) => f64::from(n as f32),
                (Floating(n), _) => n,
                (Extended(n), _) => n.rounded(width == Width::Float),
                (Address(..), _) => return None,
            };
            return Some(Floating(n));
        }
        if width == Width::Pointer {
            return match self {
                Address(..) => Some(self),
                Integer(n) => Some(Address(None, n as i64)),
                Floating(_) | Extended(_) => None,
            };
        }
        let n = match self {
            Integer(n) => n,
            // A Rust cast would turn a NaN into zero.
            Floating(n) if n.is_nan() => return None,
            Floating(n) => n as i128,
            Extended(n) => n.integer()?,
            Address(None, n) => i128::from(n),
            Address(Some(_), _) => {
                return matches!(width, Width::Long | Width::ULong).then_some(self);
            }
        };
        let converted = narrow(n, width)?;
        // Unlike integer conversions, an out-of-range float-to-integer
        // conversion is undefined even when the target type is unsigned.
        if matches!(self, Floating(_) | Extended(_)) && converted != n {
            return None;
        }
        Some(Integer(converted))
    }
}

pub(super) fn narrow(n: i128, width: Width) -> Option<i128> {
    Some(match width {
        Width::Bool => i128::from(n != 0),
        Width::Char => i128::from(n as i8),
        Width::UChar => i128::from(n as u8),
        Width::Short => i128::from(n as i16),
        Width::UShort => i128::from(n as u16),
        Width::Int => i128::from(n as i32),
        Width::UInt => i128::from(n as u32),
        Width::Long => i128::from(n as i64),
        Width::ULong => i128::from(n as u64),
        Width::Bits(field) => {
            let shift = 128 - field.bits;
            if field.signed {
                (n << shift) >> shift
            } else {
                n & ((1 << field.bits) - 1)
            }
        }
        _ => return None,
    })
}

pub(super) fn integer(ast: &Ast, id: ExprId) -> Option<i128> {
    match evaluate(ast, id)? {
        Value::Integer(n) => Some(n),
        _ => None,
    }
}

/// Whether a static object could have this initializer.
pub(super) fn constant(ast: &Ast, id: ExprId) -> bool {
    matches!(ast.expr(id), Expr::Global(_, Width::Block(_))) || evaluate(ast, id).is_some()
}

/// Whether the expression is an arithmetic constant.
pub(super) fn number(ast: &Ast, id: ExprId) -> bool {
    evaluate(ast, id).is_some_and(|value| !matches!(value, Value::Address(Some(_), _)))
}

/// Whether a condition has a known result, which an address also has.
pub(super) fn truth(ast: &Ast, id: ExprId) -> Option<bool> {
    evaluate(ast, id).map(Value::truth)
}

fn evaluate(ast: &Ast, id: ExprId) -> Option<Value> {
    use Value::*;
    let eval = |id| evaluate(ast, id);
    Some(match ast.expr(id) {
        Expr::Int(n) => Integer(n.into()),
        Expr::Extended(n) => Extended(n),
        Expr::Number(n, Width::Float) => Floating(f32::from_bits(n as u32).into()),
        Expr::Number(n, Width::Double) => Floating(f64::from_bits(n)),
        Expr::Number(n, width) => Integer(n.into()).cast(width)?,
        Expr::Cast(arg, _, to) => eval(arg)?.cast(to)?,
        Expr::Function(f) => Address(Some(DataRef::Function(f)), 0),
        Expr::Global(data, Width::Block(_)) => Address(Some(data), 0),
        Expr::LabelAddress(_, reference) => Address(Some(DataRef::Label(reference)), 0),
        Expr::Deref(pointer, Width::Block(_)) => eval(pointer)?,
        Expr::Address(target) => match ast.expr(target) {
            Expr::Global(data, _) => Address(Some(data), 0),
            Expr::Function(f) => Address(Some(DataRef::Function(f)), 0),
            Expr::Deref(pointer, _) => eval(pointer)?,
            _ => return None,
        },
        Expr::Unary(op, arg, width) => match (op, eval(arg)?) {
            (UnaryOp::LogicalNot, v) => Value::boolean(!v.truth()),
            (UnaryOp::Plus, v) => v,
            (UnaryOp::ByteSwap, Integer(n)) => Integer(match width {
                Width::UShort => (n as u16).swap_bytes().into(),
                Width::UInt => (n as u32).swap_bytes().into(),
                Width::ULong => (n as u64).swap_bytes().into(),
                _ => unreachable!(),
            }),
            (UnaryOp::ClzLong, Integer(n)) if n != 0 => Integer((n as u64).leading_zeros().into()),
            (UnaryOp::CtzLong, Integer(n)) if n != 0 => Integer(n.trailing_zeros().into()),
            (UnaryOp::FfsLong, Integer(0)) => Integer(0),
            (UnaryOp::FfsLong, Integer(n)) => Integer((n.trailing_zeros() + 1).into()),
            (UnaryOp::PopCount, Integer(n)) => Integer(n.count_ones().into()),
            (UnaryOp::Negate, Floating(n)) => Floating(-n),
            (UnaryOp::Negate, Extended(n)) => Extended(n.negated()),
            (UnaryOp::Negate, Integer(n)) => checked(-n, width)?,
            (UnaryOp::BitNot, Integer(n)) => checked(!n, width)?,
            _ => return None,
        },
        Expr::LogicalAnd(a, b) => Value::boolean(eval(a)?.truth() && eval(b)?.truth()),
        Expr::LogicalOr(a, b) => Value::boolean(eval(a)?.truth() || eval(b)?.truth()),
        Expr::Conditional(cond, a, b) => eval(if eval(cond)?.truth() { a } else { b })?,
        Expr::Binary(op, a, b, width) => match (eval(a)?, eval(b)?) {
            (Integer(a), Integer(b)) => integer_op(op, a, b, width)?,
            (Extended(a), Extended(b)) => match a.arithmetic(op, b) {
                Some(n) => Extended(n),
                None => Value::boolean(a.compare(op, b)),
            },
            (Floating(a), Floating(b)) if width == Width::Float => {
                float_op(op, a as f32, b as f32)?
            }
            (Floating(a), Floating(b)) => float_op(op, a, b)?,
            (Address(symbol, offset), rhs) => pointer_op(op, symbol, offset, rhs)?,
            _ => return None,
        },
        _ => return None,
    })
}

// Arithmetic must fit its signed type; unsigned results wrap modulo 2^N.
fn checked(n: i128, width: Width) -> Option<Value> {
    let result = narrow(n, width)?;
    (n == result || matches!(width, Width::UInt | Width::ULong)).then_some(Value::Integer(result))
}

fn integer_op(op: BinaryOp, a: i128, b: i128, width: Width) -> Option<Value> {
    use BinaryOp::*;
    let bits = if width.wide() { 64 } else { 32 };
    let n = match op {
        Add => a + b,
        Sub => a - b,
        // Only an unsigned 64-bit product can overflow the intermediate.
        Mul => a.wrapping_mul(b),
        Div => a.checked_div(b)?,
        Rem if b == -1 && a == -(1i128 << (bits - 1)) => return None,
        Rem => a.checked_rem(b)?,
        Shl if (0..bits).contains(&b) => {
            // gcc accepts masks such as ~0 << 4 and flags such as 1 << 31.
            // Allow the sign bit to be set, but still reject signed shifts
            // that lose bits.
            let shifted = a << b;
            if a >= 0 && shifted < 1i128 << bits {
                return Some(Value::Integer(narrow(shifted, width)?));
            }
            shifted
        }
        Shr if (0..bits).contains(&b) => a >> b,
        BitAnd => a & b,
        BitOr => a | b,
        BitXor => a ^ b,
        Eq => i128::from(a == b),
        Ne => i128::from(a != b),
        Lt => i128::from(a < b),
        Le => i128::from(a <= b),
        Gt => i128::from(a > b),
        Ge => i128::from(a >= b),
        _ => return None,
    };
    checked(n, width)
}

fn float_op<T>(op: BinaryOp, a: T, b: T) -> Option<Value>
where
    T: Copy
        + PartialOrd
        + Into<f64>
        + std::ops::Add<Output = T>
        + std::ops::Sub<Output = T>
        + std::ops::Mul<Output = T>
        + std::ops::Div<Output = T>,
{
    use BinaryOp::*;
    let result: f64 = match op {
        Add => a + b,
        Sub => a - b,
        Mul => a * b,
        Div => a / b,
        Eq => return Some(Value::boolean(a == b)),
        Ne => return Some(Value::boolean(a != b)),
        Lt => return Some(Value::boolean(a < b)),
        Le => return Some(Value::boolean(a <= b)),
        Gt => return Some(Value::boolean(a > b)),
        Ge => return Some(Value::boolean(a >= b)),
        _ => return None,
    }
    .into();
    // An invalid operation yields a negative NaN on x86. gcc folds it to a
    // positive one, and printf shows the sign.
    let invalid = result.is_nan() && !a.into().is_nan() && !b.into().is_nan();
    Some(Value::Floating(if invalid {
        f64::from_bits(0x7ff8 << 48)
    } else {
        result
    }))
}

fn pointer_op(op: BinaryOp, symbol: Option<DataRef>, offset: i64, rhs: Value) -> Option<Value> {
    use BinaryOp::*;
    if let PtrAdd(size) | PtrSub(size) = op {
        let Value::Integer(index) = rhs else {
            return None;
        };
        let delta = index * i128::from(size);
        let delta = if matches!(op, PtrSub(_)) {
            -delta
        } else {
            delta
        };
        let addend = i64::try_from(i128::from(offset) + delta).ok()?;
        return Some(Value::Address(symbol, addend));
    }
    let Value::Address(other, right) = rhs.cast(Width::Pointer)? else {
        return None;
    };
    if symbol != other {
        // Two unresolved symbols may alias, but neither can be null.
        if (symbol.is_none() && offset == 0) || (other.is_none() && right == 0) {
            return match op {
                PtrEq => Some(Value::boolean(false)),
                PtrNe => Some(Value::boolean(true)),
                _ => None,
            };
        }
        return None;
    }
    // Generated code compares whole addresses as unsigned. An offset from
    // a symbol can be negative.
    let order = match symbol {
        None => (offset as u64).cmp(&(right as u64)),
        Some(_) => offset.cmp(&right),
    };
    Some(match op {
        PtrDiff(size) => {
            Value::Integer(i128::from(offset.checked_sub(right)?).checked_div(size.into())?)
        }
        PtrEq => Value::boolean(offset == right),
        PtrNe => Value::boolean(offset != right),
        PtrLt => Value::boolean(order.is_lt()),
        PtrLe => Value::boolean(order.is_le()),
        PtrGt => Value::boolean(order.is_gt()),
        PtrGe => Value::boolean(order.is_ge()),
        _ => return None,
    })
}

pub(super) fn initialize(
    ast: &Ast,
    data: &mut Data,
    offset: u32,
    width: Width,
    id: ExprId,
    pos: u32,
) -> Result<(), Error> {
    let invalid = || Error::at(pos, "global initializer must be a constant");
    let value = evaluate(ast, id).ok_or_else(invalid)?;
    let bits = match value {
        Value::Extended(n) if width == Width::LongDouble => {
            data.bytes[offset as usize..][..16].copy_from_slice(&n.bytes());
            return Ok(());
        }
        Value::Integer(n) => n as u64,
        Value::Floating(n) if width == Width::Float => u64::from((n as f32).to_bits()),
        Value::Floating(n) => n.to_bits(),
        Value::Address(None, n) => n as u64,
        Value::Address(Some(target), addend) if width.wide() => {
            data.pointers.push((offset, target, addend));
            return Ok(());
        }
        _ => return Err(invalid()),
    };
    let dest = &mut data.bytes[offset as usize..];
    let size = match width {
        Width::Bool | Width::Char | Width::UChar => 1,
        Width::Short | Width::UShort => 2,
        Width::Int | Width::UInt | Width::Float => 4,
        Width::Long | Width::ULong | Width::Pointer | Width::Double => 8,
        Width::Bits(field) => {
            let dest = &mut dest[..usize::from(field.bytes)];
            let mut unit = [0; 8];
            unit[..dest.len()].copy_from_slice(dest);
            let mask = (u64::MAX >> (64 - field.bits)) << field.shift;
            let n = if field.boolean {
                u64::from(value.truth())
            } else {
                bits
            };
            let merged = (u64::from_le_bytes(unit) & !mask) | ((n << field.shift) & mask);
            dest.copy_from_slice(&merged.to_le_bytes()[..dest.len()]);
            return Ok(());
        }
        Width::LongDouble | Width::Void | Width::Block(_) => {
            unreachable!("not a scalar initializer")
        }
    };
    dest[..size].copy_from_slice(&bits.to_le_bytes()[..size]);
    Ok(())
}
