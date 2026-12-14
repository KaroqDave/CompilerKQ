//! Keep the x87 stack empty across calls and between expressions. This
//! also bounds its depth at two for arbitrarily nested expressions. xmm0
//! carries the 16-byte object representation, with the SysV red zone as
//! scratch for instructions that require a memory operand.

use super::{Asm, BinaryOp, Codegen, Cond, Mem, Reg, Width};
use crate::extended::Extended;

impl Codegen {
    pub(super) fn push_extended(&mut self) {
        self.asm.save_extended();
        self.asm.sub_rsp(16);
        self.pushed += 2;
    }

    pub(super) fn extended_binary(&mut self, op: BinaryOp) {
        // The right operand is on the stack, the left in xmm0. Reverse
        // < and <= so ja and jae also reject unordered comparisons.
        if matches!(op, BinaryOp::Lt | BinaryOp::Le) {
            self.asm.fld_extended();
            self.asm.fld_stack();
        } else {
            self.asm.fld_stack();
            self.asm.fld_extended();
        }
        self.asm.add_rsp(16);
        self.pushed -= 2;
        self.asm.x87_op(op);
    }
}

impl Asm {
    pub(super) fn load_extended(&mut self, mem: Mem) {
        self.op_mem(0x10, Reg::Rax, mem, false); // movups xmm0, mem
    }

    pub(super) fn store_extended(&mut self, mem: Mem) {
        self.op_mem(0x11, Reg::Rax, mem, false); // movups mem, xmm0
    }

    fn save_extended(&mut self) {
        self.code.extend([0x0F, 0x11, 0x44, 0x24, 0xF0]); // movups [rsp-16], xmm0
    }

    fn reload_extended(&mut self) {
        self.code.extend([0x0F, 0x10, 0x44, 0x24, 0xF0]); // movups xmm0, [rsp-16]
    }

    pub(super) fn extended_literal(&mut self, n: Extended) {
        self.mov_imm(Reg::Rdx, i32::from(n.sign_exp));
        self.mov_bits(Reg::Rax, n.significand);
        self.push(Reg::Rdx);
        self.push(Reg::Rax);
        self.add_rsp(16);
        self.reload_extended();
    }

    fn fld_stack(&mut self) {
        self.code.extend([0xDB, 0x2C, 0x24]); // fld tbyte [rsp]
    }

    pub(super) fn fld_extended(&mut self) {
        self.save_extended();
        self.code.extend([0xDB, 0x6C, 0x24, 0xF0]); // fld tbyte [rsp-16]
    }

    pub(super) fn fstp_extended(&mut self) {
        // Clear the six padding bytes before copying a result out of the frame.
        self.code.extend([0x48, 0xC7, 0x44, 0x24, 0xF8, 0, 0, 0, 0]);
        self.code.extend([0xDB, 0x7C, 0x24, 0xF0]); // fstp tbyte [rsp-16]
        self.reload_extended();
    }

    pub(super) fn negate_extended(&mut self) {
        self.save_extended();
        self.code.extend([0x80, 0x74, 0x24, 0xF9, 0x80]); // xor byte [rsp-7], 128
        self.reload_extended();
    }

    pub(super) fn increment_extended(&mut self, mem: Mem, delta: i32, postfix: bool) {
        if postfix {
            self.code.extend([0x0F, 0x28, 0xC8]); // movaps xmm1, xmm0
        }
        self.code.extend([0xD9, 0xE8]); // fld1
        self.fld_extended();
        self.x87_op(if delta > 0 {
            BinaryOp::Add
        } else {
            BinaryOp::Sub
        });
        self.store_extended(mem);
        if postfix {
            self.code.extend([0x0F, 0x28, 0xC1]); // movaps xmm0, xmm1
        }
    }

    fn x87_op(&mut self, op: BinaryOp) {
        use BinaryOp::*;
        let opcode = match op {
            Add => 0xC1, // faddp
            Sub => 0xE1, // fsubrp
            Mul => 0xC9, // fmulp
            Div => 0xF1, // fdivrp
            _ => {
                self.code.extend([0xDF, 0xE9, 0xDD, 0xD8]); // fucomip st, st(1); fstp st
                self.set_eax(match op {
                    Eq => Cond::Equal,
                    Ne => Cond::NotEqual,
                    Lt | Gt => Cond::Above,
                    Le | Ge => Cond::AboveOrEqual,
                    _ => unreachable!("not a floating comparison"),
                });
                // For unordered inputs ZF, CF and PF are all set.
                if op == Eq {
                    self.code.extend([0x0F, 0x9B, 0xC2, 0x20, 0xD0]); // setnp dl; and al, dl
                } else if op == Ne {
                    self.code.extend([0x0F, 0x9A, 0xC2, 0x08, 0xD0]); // setp dl; or al, dl
                }
                return;
            }
        };
        self.code.extend([0xDE, opcode]);
        self.fstp_extended();
    }

    pub(super) fn extend_number(&mut self, from: Width) {
        self.push(Reg::Rax);
        match from {
            Width::Float => self.code.extend([0xD9, 0x04, 0x24]), // fld dword [rsp]
            Width::Double => self.code.extend([0xDD, 0x04, 0x24]), // fld qword [rsp]
            Width::Long | Width::UInt | Width::ULong => {
                self.code.extend([0xDF, 0x2C, 0x24]); // fild qword [rsp]
            }
            _ => self.code.extend([0xDB, 0x04, 0x24]), // fild dword [rsp]
        }
        self.pop(Reg::Rax);
        if from == Width::ULong {
            // fild interprets the high bit as a sign. Adding 2^64 is
            // exact since the extended significand has all 64 bits.
            self.test(Reg::Rax, Reg::Rax);
            let low = self.jcc(Cond::GreaterOrEqual);
            self.mov_bits(Reg::Rdx, (2f64.powi(64)).to_bits());
            self.push(Reg::Rdx);
            self.code.extend([0xDC, 0x04, 0x24]); // fadd qword [rsp]
            self.pop(Reg::Rdx);
            self.patch_here(low);
        }
        self.fstp_extended();
    }

    pub(super) fn convert_extended(&mut self, to: Width) {
        if to.floating() {
            self.fld_extended();
            let opcode = if to == Width::Double { 0xDD } else { 0xD9 };
            self.code.extend([opcode, 0x5C, 0x24, 0xF8]); // fstp qword/dword [rsp-8]
            self.code.extend([0x48, 0x8B, 0x44, 0x24, 0xF8]); // mov rax, [rsp-8]
        } else {
            self.truncate_extended();
        }
        self.normalize(to);
    }

    // Extract the integral bits directly. This handles the upper half
    // of unsigned long without SSE3 or changing the x87 rounding mode.
    fn truncate_extended(&mut self) {
        self.push(Reg::Rcx);
        self.save_extended();
        self.mov_from_xmm(Reg::Rax, 0, true);
        self.code.extend([0x0F, 0xB7, 0x54, 0x24, 0xF8]); // movzx edx, word [rsp-8]
        self.mov_imm(Reg::Rcx, 16383 + 63);
        self.sub(Reg::Rcx, Reg::Rdx, false);
        self.code.extend([0x81, 0xE1, 0xFF, 0x7F, 0, 0]); // and ecx, 0x7fff
        self.code.extend([0x83, 0xF9, 64]); // cmp ecx, 64
        let small = self.jcc(Cond::AboveOrEqual);
        self.shr_cl(true, true);
        self.code.extend([0x81, 0xFA, 0, 0x80, 0, 0]); // cmp edx, 0x8000
        let positive = self.jcc(Cond::Below);
        self.neg(true);
        let done = self.jmp();
        self.patch_here(small);
        self.xor(Reg::Rax, Reg::Rax);
        self.patch_here(positive);
        self.patch_here(done);
        self.pop(Reg::Rcx);
    }
}
