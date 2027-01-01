//! Constant evaluation for the target's 80-bit x87 format. The compiler
//! runs on that same target, but Rust has no matching primitive type.

use crate::ast::BinaryOp;
use std::arch::asm;

mod literal;
pub use literal::parse;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Hash)]
pub struct Extended {
    pub significand: u64,
    pub sign_exp: u16,
}

const SIGN: u16 = 0x8000;
const BIAS: u16 = 16383;

impl Extended {
    pub fn from_integer(value: i128) -> Self {
        if value == 0 {
            return Self::default();
        }
        // Every supported integer fits exactly, including ULLONG_MAX.
        let magnitude = value.unsigned_abs() as u64;
        let shift = magnitude.leading_zeros();
        Self {
            significand: magnitude << shift,
            sign_exp: (BIAS + 63 - shift as u16) | if value < 0 { SIGN } else { 0 },
        }
    }

    pub fn integer(self) -> Option<i128> {
        let exponent = self.sign_exp & !SIGN;
        if exponent < BIAS {
            return Some(0);
        }
        let shift = (BIAS + 63).checked_sub(exponent)?;
        let value = i128::from(self.significand >> shift);
        Some(if self.sign_exp & SIGN == 0 {
            value
        } else {
            -value
        })
    }

    fn nan(self) -> bool {
        self.sign_exp & !SIGN == !SIGN && self.significand << 1 != 0
    }

    pub fn negated(mut self) -> Self {
        self.sign_exp ^= SIGN;
        self
    }

    pub fn bytes(self) -> [u8; 16] {
        (u128::from(self.significand) | (u128::from(self.sign_exp) << 64)).to_le_bytes()
    }

    // SAFETY for the x87 blocks below: repr(C) puts the explicit integer
    // bit and exponent in the first ten bytes. All memory operands refer
    // to live values of the specified sizes. Each block balances its stack.
    pub fn from_double(value: f64) -> Self {
        let mut result = Self::default();
        unsafe {
            asm!("fld qword ptr [{src}]", "fstp tbyte ptr [{dst}]",
                 src = in(reg) &value, dst = in(reg) &mut result,
                 out("st(0)") _, options(nostack));
        }
        result
    }

    pub fn rounded(self, single: bool) -> f64 {
        // A direct store to float avoids double rounding.
        if single {
            let mut value = 0f32;
            unsafe {
                asm!("fld tbyte ptr [{src}]", "fstp dword ptr [{dst}]",
                     src = in(reg) &self, dst = in(reg) &mut value,
                     out("st(0)") _, options(nostack));
            }
            f64::from(value)
        } else {
            let mut value = 0f64;
            unsafe {
                asm!("fld tbyte ptr [{src}]", "fstp qword ptr [{dst}]",
                     src = in(reg) &self, dst = in(reg) &mut value,
                     out("st(0)") _, options(nostack));
            }
            value
        }
    }

    pub fn arithmetic(self, op: BinaryOp, rhs: Self) -> Option<Self> {
        let mut result = Self::default();
        macro_rules! calculate {
            ($op:literal) => {
                unsafe {
                    asm!("fld tbyte ptr [{a}]", "fld tbyte ptr [{b}]", $op, "fstp tbyte ptr [{out}]",
                         a = in(reg) &self, b = in(reg) &rhs, out = in(reg) &mut result,
                         out("st(0)") _, out("st(1)") _, options(nostack));
                }
            };
        }
        match op {
            BinaryOp::Add => calculate!("faddp"),
            BinaryOp::Sub => calculate!("fsubp"),
            BinaryOp::Mul => calculate!("fmulp"),
            BinaryOp::Div => calculate!("fdivp"),
            _ => return None,
        }
        // As for double, gcc folds an invalid operation to a positive NaN.
        if result.nan() && !self.nan() && !rhs.nan() {
            result.sign_exp &= !SIGN;
        }
        Some(result)
    }

    pub fn compare(self, op: BinaryOp, rhs: Self) -> bool {
        let (equal, below, unordered): (u8, u8, u8);
        unsafe {
            asm!("fld tbyte ptr [{b}]", "fld tbyte ptr [{a}]", "fucomip st(0), st(1)",
                 "fstp st(0)", "sete {eq}", "setb {lt}", "setp {nan}",
                 a = in(reg) &self, b = in(reg) &rhs,
                 eq = out(reg_byte) equal, lt = out(reg_byte) below, nan = out(reg_byte) unordered,
                 out("st(0)") _, out("st(1)") _, options(nostack));
        }
        if unordered != 0 {
            return op == BinaryOp::Ne;
        }
        match op {
            BinaryOp::Eq => equal != 0,
            BinaryOp::Ne => equal == 0,
            BinaryOp::Lt => below != 0,
            BinaryOp::Le => below | equal != 0,
            BinaryOp::Gt => below | equal == 0,
            BinaryOp::Ge => below == 0,
            _ => unreachable!("not a floating comparison"),
        }
    }
}
