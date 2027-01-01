//! Atomic updates of the object at [rcx]. The value to store or combine
//! comes in rax and the result goes back there, extended like any load.

use super::{Asm, Mem, Reg, Width};
use crate::ast::{AtomicOp, BitOp};

fn bytes(width: Width) -> u32 {
    match width {
        Width::Bool | Width::Char | Width::UChar => 1,
        Width::Short | Width::UShort => 2,
        _ if width.wide() => 8,
        _ => 4,
    }
}

impl Asm {
    // The opcode just below each of these works on a single byte.
    fn locked(&mut self, opcode: u8, width: Width, modrm: u8) {
        let size = bytes(width);
        self.code.push(0xF0);
        if size == 2 {
            self.code.push(0x66);
        }
        self.rex_w(size == 8);
        self.code
            .extend([0x0F, opcode - u8::from(size == 1), modrm]);
    }

    /// `lock cmpxchg [rcx], rdx` compares with rax.
    pub(super) fn lock_cmpxchg(&mut self, width: Width) {
        self.locked(0xB1, width, 0x11);
    }

    /// `lock xadd [rcx], rax`
    fn lock_xadd(&mut self, width: Width) {
        self.locked(0xC1, width, 0x01);
    }

    // A memory xchg is implicitly locked and orders the store before
    // subsequent loads.
    fn xchg(&mut self, reg: Reg, width: Width) {
        let size = bytes(width);
        if size == 2 {
            self.code.push(0x66);
        }
        let opcode = if size == 1 { 0x86 } else { 0x87 };
        self.op_mem(opcode, reg, Mem::Indirect(Reg::Rcx), size == 8);
    }

    pub(super) fn mfence(&mut self) {
        self.code.extend([0x0F, 0xAE, 0xF0]);
    }

    pub(super) fn atomic_update(&mut self, op: AtomicOp, width: Width) {
        let wide = width.wide();
        match op {
            AtomicOp::Store { seq_cst: false } => {
                self.store(Mem::Indirect(Reg::Rcx), width, Reg::Rax);
                return;
            }
            AtomicOp::Store { seq_cst: true } => {
                self.xchg(Reg::Rax, width);
                return;
            }
            AtomicOp::Assign => {
                self.mov64(Reg::Rdx, Reg::Rax);
                self.xchg(Reg::Rdx, width);
                return;
            }
            AtomicOp::Exchange => self.xchg(Reg::Rax, width),
            AtomicOp::FetchAdd => self.lock_xadd(width),
            AtomicOp::FetchSub => {
                self.neg(wide);
                self.lock_xadd(width);
            }
            AtomicOp::AddFetch | AtomicOp::SubFetch => {
                // Derive the new value from the old value returned by xadd.
                // A second load could observe another thread's update.
                if op == AtomicOp::SubFetch {
                    self.neg(wide);
                }
                self.mov64(Reg::Rdx, Reg::Rax);
                self.lock_xadd(width);
                self.add(Reg::Rax, Reg::Rdx, wide);
            }
            AtomicOp::Bits { op, updated } => {
                self.mov64(Reg::Rsi, Reg::Rax);
                self.load(Reg::Rax, Mem::Indirect(Reg::Rcx), width);
                let retry = self.code.len();
                self.mov64(Reg::Rdx, Reg::Rax);
                match op {
                    BitOp::And | BitOp::Nand => self.and(Reg::Rdx, Reg::Rsi, wide),
                    BitOp::Or => self.or(Reg::Rdx, Reg::Rsi, wide),
                    BitOp::Xor => self.bit_xor(Reg::Rdx, Reg::Rsi, wide),
                }
                if op == BitOp::Nand {
                    self.rex_w(wide);
                    self.code.extend([0xF7, 0xD2]); // not rdx
                }
                // On failure cmpxchg leaves the current value in rax.
                self.lock_cmpxchg(width);
                let back = retry as isize - (self.code.len() as isize + 2);
                self.code.extend([0x75, back as i8 as u8]); // jne retry
                if updated {
                    self.mov64(Reg::Rax, Reg::Rdx);
                }
            }
        }
        // A 32-bit operation already clears the upper half.
        if bytes(width) < 4 {
            self.normalize(width);
        }
    }
}
