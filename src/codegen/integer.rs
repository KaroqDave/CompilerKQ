//! Integer builtins that baseline x86-64 has no single instruction for.

use super::{Asm, Cond, Mem, Reg, Width};
use crate::ast::Arithmetic;

impl Asm {
    /// Counts the set bits of rax by adding neighbouring fields of 1, 2
    /// and 4 bits. A multiplication then adds up all the bytes.
    pub(super) fn popcount(&mut self) {
        let shifted = |asm: &mut Self, count| {
            asm.mov64(Reg::Rdx, Reg::Rax);
            asm.shr_imm(Reg::Rdx, count, true, false);
        };
        shifted(self, 1);
        self.mov_bits(Reg::Rcx, 0x5555_5555_5555_5555);
        self.and(Reg::Rdx, Reg::Rcx, true);
        self.sub64(Reg::Rax, Reg::Rdx);
        shifted(self, 2);
        self.mov_bits(Reg::Rcx, 0x3333_3333_3333_3333);
        self.and(Reg::Rax, Reg::Rcx, true);
        self.and(Reg::Rdx, Reg::Rcx, true);
        self.add64(Reg::Rax, Reg::Rdx);
        shifted(self, 4);
        self.add64(Reg::Rax, Reg::Rdx);
        self.mov_bits(Reg::Rcx, 0x0F0F_0F0F_0F0F_0F0F);
        self.and(Reg::Rax, Reg::Rcx, true);
        self.mov_bits(Reg::Rcx, 0x0101_0101_0101_0101);
        self.imul(true);
        self.shr_imm(Reg::Rax, 56, true, false);
    }

    /// Undefined for zero, like the builtin.
    pub(super) fn ctz_long(&mut self) {
        self.code.extend([0x48, 0x0F, 0xBC, 0xC0]); // bsf rax, rax
    }

    pub(super) fn ffs_long(&mut self) {
        self.mov_int(Reg::Rdx, -1);
        self.ctz_long();
        self.code.extend([0x0F, 0x44, 0xC2]); // cmovz eax, edx
        self.add_imm(Reg::Rax, 1, false);
    }

    /// Stores rax `op` rcx at [rdi] and yields whether the exact result
    /// did not fit. Both operands were extended to 64 bits, so the result
    /// fits in the 128 bits of rdx:rax.
    pub(super) fn overflow(&mut self, op: Arithmetic, signed: (bool, bool), width: Width) {
        // The upper halves of sign-extended or zero-extended operands.
        let upper = |asm: &mut Self, upper, value, signed| {
            if signed {
                asm.mov64(upper, value);
                asm.shr_imm(upper, 63, true, true);
            } else {
                asm.xor(upper, upper);
            }
        };
        upper(self, Reg::Rdx, Reg::Rax, signed.0);
        upper(self, Reg::Rsi, Reg::Rcx, signed.1);
        match op {
            Arithmetic::Add => {
                self.add64(Reg::Rax, Reg::Rcx);
                self.op_reg_reg(0x11, Reg::Rdx, Reg::Rsi, true); // adc
            }
            Arithmetic::Sub => {
                self.sub64(Reg::Rax, Reg::Rcx);
                self.op_reg_reg(0x19, Reg::Rdx, Reg::Rsi, true); // sbb
            }
            Arithmetic::Mul => {
                // An unsigned product counts each negative operand 2^64 too
                // high. Take the other operand off the upper half for it.
                self.and(Reg::Rdx, Reg::Rcx, true);
                self.and(Reg::Rsi, Reg::Rax, true);
                self.add64(Reg::Rsi, Reg::Rdx);
                self.code.extend([0x48, 0xF7, 0xE1]); // mul rcx
                self.sub64(Reg::Rdx, Reg::Rsi);
            }
        }
        self.store(Mem::Indirect(Reg::Rdi), width, Reg::Rax);
        // The stored bits must extend to the whole 128-bit result.
        let bits = match width {
            Width::Char | Width::UChar => 8,
            Width::Short | Width::UShort => 16,
            Width::Int | Width::UInt => 32,
            _ => 64,
        };
        let result_signed = !width.unsigned();
        self.mov64(Reg::Rcx, Reg::Rax);
        self.shl_imm(Reg::Rcx, 64 - bits, true);
        self.shr_imm(Reg::Rcx, 64 - bits, true, result_signed);
        upper(self, Reg::Rsi, Reg::Rcx, result_signed);
        self.bit_xor(Reg::Rcx, Reg::Rax, true);
        self.bit_xor(Reg::Rdx, Reg::Rsi, true);
        self.or(Reg::Rcx, Reg::Rdx, true);
        self.set_eax(Cond::NotEqual);
    }
}
