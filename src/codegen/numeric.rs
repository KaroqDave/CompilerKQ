//! Numeric operations on the bit patterns held in rax and rcx. Casts may
//! use rdx and xmm0..1, but must preserve a pending right operand in rcx,
//! the lvalue address in rdi and the bit-field storage unit in r8.

use super::{Asm, BinaryOp, Cond, Mem, Reg, Width};
use crate::ast::BitField;

impl Width {
    pub(super) fn unsigned(self) -> bool {
        matches!(
            self.scalar(),
            Self::Bool | Self::UChar | Self::UShort | Self::UInt | Self::ULong | Self::Pointer
        )
    }
}

impl Asm {
    pub(super) fn storage(field: BitField) -> Width {
        match field.bytes {
            1 => Width::UChar,
            2 => Width::UShort,
            4 => Width::UInt,
            8 => Width::ULong,
            _ => unreachable!("invalid bit-field storage unit"),
        }
    }

    /// Shift the field's sign bit to the top, then extend down to bit 0.
    /// A simple load can target any argument register and has no scratch.
    pub(super) fn extract(&mut self, reg: Reg, field: BitField) {
        let wide = field.bytes == 8;
        let excess = (if wide { 64 } else { 32 }) - field.bits;
        self.shl_imm(reg, excess - field.shift, wide);
        self.shr_imm(reg, excess, wide, field.signed);
        if wide && field.bits <= 32 {
            self.mov(reg, reg);
        }
    }

    /// Preserve the other fields across the update, reading the unit only
    /// once even when both the old and new values of a field are needed.
    pub(super) fn prepare_store(&mut self, mem: Mem, width: Width, update: bool) {
        if let Width::Bits(field) = width {
            if field.bits != field.bytes * 8 {
                self.load(Reg::R8, mem, Self::storage(field));
                if update {
                    self.mov64(Reg::Rax, Reg::R8);
                    self.extract(Reg::Rax, field);
                }
                return;
            }
        }
        if update {
            self.load(Reg::Rax, mem, width);
        }
    }

    pub(super) fn store_field(&mut self, mem: Mem, field: BitField, reg: Reg) {
        let storage = Self::storage(field);
        if field.bits == field.bytes * 8 {
            self.store(mem, storage, reg);
            return;
        }
        // Replace only the differing bits under the field mask. Keep the
        // converted expression result in rax, or the postfix value in rsi.
        debug_assert!(reg == Reg::Rax);
        let wide = storage.wide();
        let mask = ((1_u64 << field.bits) - 1) << field.shift;
        self.mov64(Reg::Rcx, reg);
        self.shl_imm(Reg::Rcx, field.shift, wide);
        self.bit_xor(Reg::Rcx, Reg::R8, wide);
        self.mov_bits(Reg::Rdx, mask);
        self.and(Reg::Rcx, Reg::Rdx, wide);
        self.bit_xor(Reg::R8, Reg::Rcx, wide);
        self.store(mem, storage, Reg::R8);
    }

    pub(super) fn shl_imm(&mut self, reg: Reg, count: u8, wide: bool) {
        if count != 0 {
            self.rex(wide, reg, Reg::Rax, false);
            self.code.extend([0xC1, 0xE0 | reg.low(), count]);
        }
    }

    pub(super) fn shr_imm(&mut self, reg: Reg, count: u8, wide: bool, signed: bool) {
        if count != 0 {
            self.rex(wide, reg, Reg::Rax, false);
            let op = if signed { 0xF8 } else { 0xE8 };
            self.code.extend([0xC1, op | reg.low(), count]);
        }
    }

    /// Normalize a value already in the low bits of rax, e.g. an ABI
    /// result whose upper bits are unspecified.
    pub(super) fn normalize(&mut self, width: Width) {
        match width {
            Width::Bool | Width::UChar => self.code.extend([0x0F, 0xB6, 0xC0]),
            Width::Char => self.code.extend([0x0F, 0xBE, 0xC0]),
            Width::UShort => self.code.extend([0x0F, 0xB7, 0xC0]),
            Width::Short => self.code.extend([0x0F, 0xBF, 0xC0]),
            Width::Int | Width::UInt | Width::Float => self.mov(Reg::Rax, Reg::Rax),
            Width::Bits(field) => {
                let wide = field.bits > 32;
                let excess = (if wide { 64 } else { 32 }) - field.bits;
                if field.bits == 32 {
                    self.mov(Reg::Rax, Reg::Rax);
                } else {
                    self.shl_imm(Reg::Rax, excess, wide);
                    self.shr_imm(Reg::Rax, excess, wide, field.signed);
                }
            }
            Width::Long
            | Width::ULong
            | Width::Pointer
            | Width::Double
            | Width::LongDouble
            | Width::Void
            | Width::Block(_) => {}
        }
    }

    pub(super) fn test_value(&mut self, width: Width) {
        if width == Width::LongDouble {
            // The explicit significand is zero only for the two zeroes.
            self.mov_from_xmm(Reg::Rax, 0, true);
            self.test(Reg::Rax, Reg::Rax);
        } else if width.floating() {
            // Discard the sign so that both zeroes are false, all NaNs true.
            self.shl_imm(Reg::Rax, 1, width.wide());
        } else {
            self.test(Reg::Rax, Reg::Rax);
        }
    }

    pub(super) fn cast(&mut self, from: Width, to: Width) {
        if from == to || to == Width::Void {
            return;
        }
        let from = from.scalar();
        if to.scalar() == Width::Bool {
            self.test_value(from);
            self.set_eax(Cond::NotEqual);
        } else if to == Width::LongDouble {
            self.extend_number(from);
        } else if from == Width::LongDouble {
            self.convert_extended(to);
        } else if from.floating() {
            self.mov_to_xmm(0, Reg::Rax, from.wide());
            if to.floating() {
                self.sse(from, 0x5A, 0xC0); // cvtss2sd or cvtsd2ss
                self.mov_from_xmm(Reg::Rax, 0, to.wide());
            } else {
                self.float_to_int(from, to.scalar());
                if !matches!(to, Width::Int | Width::Long | Width::ULong) {
                    self.normalize(to);
                }
            }
        } else if to.floating() {
            self.int_to_float(from, to);
            self.mov_from_xmm(Reg::Rax, 0, to.wide());
        } else if to.scalar().wide() {
            if matches!(from, Width::Char | Width::Short | Width::Int) {
                self.code.extend([0x48, 0x63, 0xC0]); // movsxd rax, eax
            }
            if let Width::Bits(_) = to {
                self.normalize(to);
            }
        } else if from.wide() || !matches!(to, Width::Int | Width::UInt) {
            self.normalize(to);
        }
    }

    /// `btc` changes a floating sign without disturbing a NaN payload.
    pub(super) fn flip_sign(&mut self, wide: bool) {
        self.rex_w(wide);
        self.code
            .extend([0x0F, 0xBA, 0xF8, if wide { 63 } else { 31 }]);
    }

    /// `movd` or `movq` between a general register and xmm0..7.
    fn xmm_move(&mut self, opcode: u8, xmm: u8, reg: Reg, wide: bool) {
        debug_assert!(xmm < 8);
        self.code.push(0x66);
        self.rex(wide, reg, Reg::Rax, false);
        self.code
            .extend([0x0F, opcode, 0xC0 | (xmm << 3) | reg.low()]);
    }

    pub(super) fn mov_to_xmm(&mut self, xmm: u8, src: Reg, wide: bool) {
        self.xmm_move(0x6E, xmm, src, wide);
    }

    pub(super) fn mov_from_xmm(&mut self, dst: Reg, xmm: u8, wide: bool) {
        self.xmm_move(0x7E, xmm, dst, wide);
    }

    fn scalar_prefix(&mut self, width: Width) {
        self.code
            .push(if width == Width::Double { 0xF2 } else { 0xF3 });
    }

    fn sse(&mut self, width: Width, opcode: u8, modrm: u8) {
        self.scalar_prefix(width);
        self.code.extend([0x0F, opcode, modrm]);
    }

    pub(super) fn float_binary(&mut self, op: BinaryOp, width: Width) {
        // SSE2 has ordered < and <=, but not ordered > and >=.
        let reverse = matches!(op, BinaryOp::Gt | BinaryOp::Ge);
        self.mov_to_xmm(u8::from(reverse), Reg::Rax, width.wide());
        self.mov_to_xmm(u8::from(!reverse), Reg::Rcx, width.wide());
        let opcode = match op {
            BinaryOp::Add => 0x58,
            BinaryOp::Sub => 0x5C,
            BinaryOp::Mul => 0x59,
            BinaryOp::Div => 0x5E,
            _ => {
                // cmpss/cmpsd produces a mask. Only != accepts unordered.
                let predicate = match op {
                    BinaryOp::Eq => 0,
                    BinaryOp::Lt | BinaryOp::Gt => 1,
                    BinaryOp::Le | BinaryOp::Ge => 2,
                    BinaryOp::Ne => 4,
                    _ => unreachable!("not a floating-point operator"),
                };
                self.sse(width, 0xC2, 0xC1);
                self.code.push(predicate);
                self.mov_from_xmm(Reg::Rax, 0, false);
                self.neg(false);
                return;
            }
        };
        self.sse(width, opcode, 0xC1);
        self.mov_from_xmm(Reg::Rax, 0, width.wide());
    }

    /// Conversion branches span only a fixed-size sequence of instructions.
    pub(super) fn patch_here(&mut self, at: usize) {
        let distance = (self.code.len() - (at + 4)) as i32;
        self.code[at..at + 4].copy_from_slice(&distance.to_le_bytes());
    }

    fn cvtsi(&mut self, width: Width, wide: bool) {
        self.scalar_prefix(width);
        self.rex_w(wide);
        self.code.extend([0x0F, 0x2A, 0xC0]);
    }

    fn cvtt(&mut self, width: Width, wide: bool) {
        self.scalar_prefix(width);
        self.rex_w(wide);
        self.code.extend([0x0F, 0x2C, 0xC0]);
    }

    fn int_to_float(&mut self, from: Width, to: Width) {
        if from != Width::ULong {
            // UInt already has a zero upper half; convert it as signed long.
            self.cvtsi(to, from.wide() || from == Width::UInt);
            return;
        }
        self.test(Reg::Rax, Reg::Rax);
        let low = self.jcc(Cond::GreaterOrEqual);
        // SSE2 only converts signed integers. Halve the upper range and
        // keep a sticky low bit so that rounding still sees broken ties.
        self.mov(Reg::Rdx, Reg::Rax);
        self.code.extend([0x83, 0xE2, 1]); // and edx, 1
        self.shr_imm(Reg::Rax, 1, true, false);
        self.or(Reg::Rax, Reg::Rdx, true);
        self.cvtsi(to, true);
        self.sse(to, 0x58, 0xC0); // double the rounded result
        let end = self.jmp();
        self.patch_here(low);
        self.cvtsi(to, true);
        self.patch_here(end);
    }

    fn float_to_int(&mut self, from: Width, to: Width) {
        if to != Width::ULong {
            self.cvtt(from, to.wide() || to == Width::UInt);
            return;
        }
        let halfway = if from == Width::Float {
            u64::from(((1_u64 << 63) as f32).to_bits())
        } else {
            ((1_u64 << 63) as f64).to_bits()
        };
        self.mov_bits(Reg::Rdx, halfway);
        self.mov_to_xmm(1, Reg::Rdx, from.wide());
        if from.wide() {
            self.code.push(0x66);
        }
        self.code.extend([0x0F, 0x2E, 0xC1]); // ucomiss/ucomisd xmm0, xmm1
        let low = self.jcc(Cond::Below);
        // Subtract exactly 2^63, then restore it in integer space.
        self.sse(from, 0x5C, 0xC1);
        self.cvtt(from, true);
        self.flip_sign(true);
        let end = self.jmp();
        self.patch_here(low);
        self.cvtt(from, true);
        self.patch_here(end);
    }
}
