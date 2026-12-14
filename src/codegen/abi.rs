//! System V AMD64 arguments and return values. Integer and vector
//! registers run out independently; the remaining arguments share one stack.

use super::{
    ARG_REGS, Asm, Ast, Codegen, Cond, Expr, ExprId, Function, Mem, Reg, Slot, Width, is_simple,
};
use crate::ast::{Abi, Argument, Registers, ResultValue, XMM_ARGS};

const RESULT_REGS: [Reg; 2] = [Reg::Rax, Reg::Rdx];
const FP_BASE: i32 = ARG_REGS.len() as i32 * 8;
const SAVE_END: i32 = FP_BASE + XMM_ARGS as i32 * 16;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArgReg {
    Gp(u8),
    Callee,
    Xmm(u8),
    Record(Registers, Abi),
}

impl ArgReg {
    fn at(abi: Abi, start: Registers) -> Self {
        match abi.width {
            Width::Block(_) => Self::Record(start, abi),
            width if width.floating() => Self::Xmm(start.fp),
            _ => Self::Gp(start.gp),
        }
    }

    fn destination(self) -> Reg {
        match self {
            Self::Gp(i) => ARG_REGS[i as usize],
            Self::Callee => Reg::R11,
            Self::Xmm(_) => Reg::Rax,
            Self::Record(..) => unreachable!("record spans multiple registers"),
        }
    }
}

/// The initial cursors of a va_list, before reading any unnamed arguments.
#[derive(Clone, Copy)]
pub(super) struct VaStart {
    gp_offset: i32,
    fp_offset: i32,
    overflow: Slot,
    save: Slot,
}

impl Codegen {
    pub(super) fn prologue(&mut self, func: &Function) {
        self.result = func.result;
        self.asm.push(Reg::Rbp);
        self.asm.mov_rbp_rsp();
        if func.frame_size > 0 {
            self.asm.sub_rsp(func.frame_size);
        }
        let mut named = Registers::default();
        for &(slot, width) in &func.params {
            self.asm.spill(slot, width, &mut named, &ARG_REGS);
        }

        self.va_start = func.va_save.map(|save| {
            for (i, &reg) in ARG_REGS.iter().enumerate().skip(named.gp as usize) {
                self.asm
                    .store(Mem::Slot(save + i as i32 * 8), Width::ULong, reg);
            }
            // al is an upper bound on the number of vector arguments. Only
            // the low eightbyte of each 16-byte slot can hold our types.
            if named.fp < XMM_ARGS {
                self.asm.cmp_al(named.fp);
                let skip = self.asm.jcc(Cond::BelowOrEqual);
                for i in named.fp..XMM_ARGS {
                    self.asm
                        .store_xmm(save + FP_BASE + i as i32 * 16, i, Width::Double);
                }
                self.patch(skip, self.asm.code.len());
            }
            VaStart {
                gp_offset: named.gp as i32 * 8,
                fp_offset: FP_BASE + named.fp as i32 * 16,
                overflow: 16 + func.stack_args as Slot,
                save,
            }
        });
    }

    pub(super) fn call(
        &mut self,
        ast: &Ast,
        func: ExprId,
        args: &[Argument],
        result: ResultValue,
        variadic: bool,
    ) {
        let stack_args = args.iter().rev().filter(|a| a.register.is_none());
        let stack = stack_args
            .clone()
            .map(|a| a.abi.width.words() as usize + usize::from(a.pad_before))
            .sum::<usize>();
        // The first stack argument must be at the lowest address, with rsp
        // aligned to 16 even inside another expression's temporary pushes.
        let padding = (self.pushed + stack) % 2;
        if padding != 0 {
            self.asm.sub_rsp(8);
            self.pushed += 1;
        }
        for arg in stack_args {
            self.expr(ast, arg.id);
            match arg.abi.width {
                Width::Block(_) => self.push_record(arg.abi.width),
                Width::LongDouble => self.push_extended(),
                _ => self.push_rax(),
            }
            if arg.pad_before {
                self.asm.sub_rsp(8);
                self.pushed += 1;
            }
        }

        // Evaluate each record just once and save the value, not its address.
        // No register is filled until all nested calls and copies are done.
        let indirect =
            (!matches!(ast.expr(func), Expr::Function(_))).then_some((func, ArgReg::Callee));
        let registers = args
            .iter()
            .filter_map(|a| Some((a.id, ArgReg::at(a.abi, a.register?))));
        let mut last = None;
        for (arg, reg) in indirect.into_iter().chain(registers.clone().rev()) {
            if matches!(reg, ArgReg::Record(..)) || !is_simple(ast, arg) {
                if last.take().is_some() {
                    self.push_rax();
                }
                self.expr(ast, arg);
                if let ArgReg::Record(_, abi) = reg {
                    self.push_record(abi.width);
                } else {
                    last = Some(reg);
                }
            }
        }
        if let Some(reg) = last {
            match reg {
                ArgReg::Xmm(xmm) => self.asm.mov_to_xmm(xmm, Reg::Rax, true),
                _ => self.asm.mov64(reg.destination(), Reg::Rax),
            }
        }
        let mut fp = 0;
        for (arg, reg) in registers.chain(indirect) {
            if let ArgReg::Record(start, abi) = reg {
                fp += self.pop_record(abi, start, &ARG_REGS, Reg::Rax);
                continue;
            }
            if matches!(reg, ArgReg::Xmm(_)) {
                fp += 1;
            }
            if Some(reg) == last {
                continue;
            }
            let dst = reg.destination();
            if is_simple(ast, arg) {
                self.load_simple(ast, dst, arg);
            } else {
                self.pop(dst);
            }
            if let ArgReg::Xmm(xmm) = reg {
                self.asm.mov_to_xmm(xmm, dst, true);
            }
        }
        if result.abi.memory() {
            self.asm.address(Reg::Rdi, Mem::Slot(result.slot));
        }
        if variadic {
            if fp == 0 {
                self.asm.xor(Reg::Rax, Reg::Rax);
            } else {
                self.asm.mov_imm(Reg::Rax, i32::from(fp));
            }
        }
        if let Expr::Function(id) = ast.expr(func) {
            let at = self.asm.call();
            self.calls.push((at, id));
            if let Some(recording) = &mut self.recording {
                recording.call(at, func);
            }
        } else {
            self.asm.call_reg(Reg::R11);
        }
        let drop = stack + padding;
        if drop != 0 {
            match i32::try_from(drop * 8) {
                Ok(bytes) => self.asm.add_rsp(bytes as u32),
                Err(_) => self.too_large = true,
            }
            self.pushed -= drop;
        }
        let width = result.abi.width;
        if result.abi.x87() {
            self.asm.fstp_extended();
            if matches!(width, Width::Block(_)) {
                self.asm.store_extended(Mem::Slot(result.slot));
                self.asm.address(Reg::Rax, Mem::Slot(result.slot));
            }
        } else if matches!(width, Width::Block(_)) {
            if !result.abi.memory() {
                let mut regs = Registers::default();
                for (i, part) in result.abi.parts().enumerate() {
                    let slot = result.slot + i as Slot * 8;
                    self.asm.spill(slot, part, &mut regs, &RESULT_REGS);
                }
            }
            self.asm.address(Reg::Rax, Mem::Slot(result.slot));
        } else if width.floating() {
            self.asm.mov_from_xmm(Reg::Rax, 0, width.wide());
        } else if width != Width::Void {
            // The ABI leaves bits above the return type unspecified.
            self.asm.normalize(width);
        }
    }

    pub(super) fn return_value(&mut self) {
        let ResultValue { abi, slot } = self.result;
        if abi.x87() {
            if matches!(abi.width, Width::Block(_)) {
                self.asm.load_extended(Mem::Indirect(Reg::Rax));
            }
            self.asm.fld_extended();
        } else if let Width::Block(size) = abi.width {
            if abi.memory() {
                self.asm.mov64(Reg::Rsi, Reg::Rax);
                self.asm.load(Reg::Rdi, Mem::Slot(slot), Width::Pointer);
                // The caller also receives its original buffer address in rax.
                self.asm.mov64(Reg::Rax, Reg::Rdi);
                self.asm.mov_imm(Reg::Rcx, size as i32);
                self.asm.rep_movsb();
            } else {
                self.push_record(abi.width);
                self.pop_record(abi, Registers::default(), &RESULT_REGS, Reg::Rcx);
            }
        } else if abi.width.floating() {
            self.asm.mov_to_xmm(0, Reg::Rax, abi.width.wide());
        }
    }

    // The scratch register must be outside the destination bank. An
    // earlier part of the same record may already occupy rax or rcx.
    fn pop_record(&mut self, abi: Abi, mut regs: Registers, gp: &[Reg], scratch: Reg) -> u8 {
        let first = regs.fp;
        for part in abi.parts() {
            let index = regs.next(part);
            if part.floating() {
                self.pop(scratch);
                self.asm.mov_to_xmm(index, scratch, true);
            } else {
                self.pop(gp[index as usize]);
            }
        }
        // An aligned zero-length tail can leave an entire word of padding.
        if abi.register_words() < abi.width.words() {
            self.asm.add_rsp(8);
            self.pushed -= 1;
        }
        regs.fp - first
    }

    fn push_record(&mut self, width: Width) {
        let Width::Block(size) = width else {
            unreachable!()
        };
        // Copy only the bytes in the object, even when the last word
        // straddles the end of a readable page.
        let bytes = size.next_multiple_of(8);
        self.asm.sub_rsp(bytes);
        self.pushed += bytes as usize / 8;
        self.asm.mov64(Reg::Rsi, Reg::Rax);
        self.asm.mov64(Reg::Rdi, Reg::Rsp);
        self.asm.mov_imm(Reg::Rcx, size as i32);
        self.asm.rep_movsb();
    }

    pub(super) fn va_expr(&mut self, ast: &Ast, expr: Expr) {
        match expr {
            Expr::VaStart(list) => {
                self.expr(ast, list);
                let va = self.va_start.expect("va_start in a variadic function");
                self.asm.va_init_offset(GP_OFFSET, va.gp_offset);
                self.asm.va_init_offset(FP_OFFSET, va.fp_offset);
                self.asm.va_init_pointer(OVERFLOW, va.overflow);
                self.asm.va_init_pointer(SAVE_AREA, va.save);
            }
            Expr::VaArg(list, result) => {
                self.expr(ast, list);
                let width = result.abi.width;
                if let Width::Block(size) = width {
                    self.va_record(result, size);
                    return;
                }
                if width == Width::LongDouble {
                    self.asm.va_overflow(result.abi, 16);
                    self.asm.load_extended(Mem::Indirect(Reg::Rdx));
                    return;
                }
                let (offset, end, stride) = if width.floating() {
                    (FP_OFFSET, SAVE_END, 16)
                } else {
                    (GP_OFFSET, FP_BASE, 8)
                };
                let overflow = self.new_label();
                let load = self.new_label();
                self.asm.va_load_offset(offset);
                self.asm.cmp_ecx(end);
                self.jump_if(Cond::AboveOrEqual, overflow);
                self.asm.va_load_pointer(SAVE_AREA);
                self.asm.add64(Reg::Rdx, Reg::Rcx);
                self.asm.va_advance(offset, stride);
                self.jump(load);
                self.place(overflow);
                self.asm.va_load_pointer(OVERFLOW);
                self.asm.va_advance(OVERFLOW, 8);
                self.place(load);
                self.asm.load(Reg::Rax, Mem::Indirect(Reg::Rdx), width);
            }
            Expr::VaCopy(dst, src) => {
                self.operands(ast, dst, src);
                self.asm.mov64(Reg::Rdi, Reg::Rax);
                self.asm.mov64(Reg::Rsi, Reg::Rcx);
                self.asm.mov_imm(Reg::Rcx, 24);
                self.asm.rep_movsb();
            }
            // No resources to release, but the operand may have side effects.
            Expr::VaEnd(list) => self.expr(ast, list),
            _ => unreachable!("not a stdarg operation"),
        }
    }

    fn va_record(&mut self, result: ResultValue, size: u32) {
        let ResultValue { abi, slot } = result;
        let done = self.new_label();
        if !abi.memory() && !abi.x87() {
            // Test both banks before advancing either. A failed allocation
            // leaves the registers available to subsequent va_arg calls.
            let overflow = self.new_label();
            let used = abi.registers();
            for (field, end, count, stride) in [
                (GP_OFFSET, FP_BASE, used.gp, 8),
                (FP_OFFSET, SAVE_END, used.fp, 16),
            ] {
                if count != 0 {
                    self.asm.va_load_offset(field);
                    self.asm.cmp_ecx(end - (i32::from(count) - 1) * stride);
                    self.jump_if(Cond::AboveOrEqual, overflow);
                }
            }
            for (i, part) in abi.parts().enumerate() {
                let (offset, stride) = if part.floating() {
                    (FP_OFFSET, 16)
                } else {
                    (GP_OFFSET, 8)
                };
                self.asm.va_load_offset(offset);
                self.asm.va_load_pointer(SAVE_AREA);
                self.asm.add64(Reg::Rdx, Reg::Rcx);
                self.asm.va_advance(offset, stride);
                self.asm
                    .load(Reg::Rcx, Mem::Indirect(Reg::Rdx), Width::ULong);
                self.asm
                    .store(Mem::Slot(slot + i as Slot * 8), Width::ULong, Reg::Rcx);
            }
            self.jump(done);
            self.place(overflow);
        }
        self.asm.va_overflow(abi, size.next_multiple_of(8));
        self.asm.mov64(Reg::Rsi, Reg::Rdx);
        self.asm.address(Reg::Rdi, Mem::Slot(slot));
        self.asm.mov_imm(Reg::Rcx, size as i32);
        self.asm.rep_movsb();
        self.place(done);
        self.asm.address(Reg::Rax, Mem::Slot(slot));
    }
}

// Offsets in the SysV va_list: two 32-bit cursors followed by two pointers.
const GP_OFFSET: u8 = 0;
const FP_OFFSET: u8 = 4;
const OVERFLOW: u8 = 8;
const SAVE_AREA: u8 = 16;

impl Asm {
    fn spill(&mut self, slot: Slot, part: Width, regs: &mut Registers, gp: &[Reg]) {
        let index = regs.next(part);
        if part.floating() {
            self.store_xmm(slot, index, part);
        } else {
            self.store(Mem::Slot(slot), part, gp[index as usize]);
        }
    }

    /// movss or movsd [rbp + slot], xmmN
    fn store_xmm(&mut self, slot: Slot, xmm: u8, width: Width) {
        let prefix = if width == Width::Double { 0xF2 } else { 0xF3 };
        self.code.extend([prefix, 0x0F, 0x11, 0x85 | (xmm << 3)]);
        self.code.extend(slot.to_le_bytes());
    }

    pub(super) fn call_reg(&mut self, reg: Reg) {
        self.rex(false, reg, Reg::Rax, false);
        self.code.extend([0xFF, 0xD0 | reg.low()]);
    }

    fn cmp_al(&mut self, value: u8) {
        self.code.extend([0x3C, value]);
    }

    fn cmp_ecx(&mut self, value: i32) {
        self.code.extend([0x81, 0xF9]);
        self.code.extend(value.to_le_bytes());
    }

    /// mov dword [rax + field], value
    fn va_init_offset(&mut self, field: u8, value: i32) {
        self.code.extend([0xC7, 0x40, field]);
        self.code.extend(value.to_le_bytes());
    }

    fn va_init_pointer(&mut self, field: u8, slot: Slot) {
        self.address(Reg::Rcx, Mem::Slot(slot));
        self.code.extend([0x48, 0x89, 0x48, field]);
    }

    /// mov ecx, [rax + field]
    fn va_load_offset(&mut self, field: u8) {
        self.code.extend([0x8B, 0x48, field]);
    }

    /// mov rdx, [rax + field]
    fn va_load_pointer(&mut self, field: u8) {
        self.code.extend([0x48, 0x8B, 0x50, field]);
    }

    fn va_overflow(&mut self, abi: Abi, bytes: u32) {
        self.va_load_pointer(OVERFLOW);
        if abi.align16 {
            // Round up the actual overflow pointer, including after any
            // named or unnamed arguments occupying an odd number of words.
            self.add_imm(Reg::Rdx, 15, true);
            self.code.extend([0x48, 0x83, 0xE2, 0xF0]); // and rdx, -16
            self.code.extend([0x48, 0x89, 0x50, OVERFLOW]); // mov [rax+8], rdx
        }
        self.va_advance(OVERFLOW, bytes);
    }

    /// add dword/qword [rax + field], stride
    fn va_advance(&mut self, field: u8, stride: u32) {
        if field == OVERFLOW {
            self.code.push(0x48);
        }
        if stride <= 127 {
            self.code.extend([0x83, 0x40, field, stride as u8]);
        } else {
            self.code.extend([0x81, 0x40, field]);
            self.code.extend(stride.to_le_bytes());
        }
    }
}
