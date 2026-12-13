//! System V AMD64 arguments and return values. Integer and vector
//! registers run out independently; the remaining arguments share one stack.

use super::{
    ARG_REGS, Asm, Ast, Codegen, Cond, Expr, ExprId, Function, Mem, Reg, Slot, Width, is_simple,
};
use crate::ast::{Argument, Registers, XMM_ARGS};

const FP_BASE: i32 = ARG_REGS.len() as i32 * 8;
const SAVE_END: i32 = FP_BASE + XMM_ARGS as i32 * 16;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArgReg {
    Gp(u8),
    Callee,
    Xmm(u8),
}

impl ArgReg {
    fn at(width: Width, index: u8) -> Self {
        if width.floating() {
            Self::Xmm(index)
        } else {
            Self::Gp(index)
        }
    }

    fn destination(self) -> Reg {
        match self {
            Self::Gp(i) => ARG_REGS[i as usize],
            Self::Callee => Reg::R11,
            Self::Xmm(_) => Reg::Rax,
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
            let index = named
                .allocate(width)
                .expect("only register parameters need spilling");
            if width.floating() {
                self.asm.store_xmm(slot, index, width);
            } else {
                self.asm
                    .store(Mem::Slot(slot), width, ARG_REGS[index as usize]);
            }
        }

        self.va_start = func.va_save.map(|save| {
            for (i, &reg) in ARG_REGS.iter().enumerate().skip(named.gp as usize) {
                self.asm
                    .store(Mem::Slot(save + i as i32 * 8), Width::ULong, reg);
            }
            // al is an upper bound on the number of vector arguments. Only
            // the low double of each 16-byte slot can hold a scalar vararg.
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
        width: Width,
        variadic: bool,
    ) {
        let stack_args = args.iter().rev().filter(|a| a.register.is_none());
        let stack = stack_args
            .clone()
            .map(|a| a.width.words() as usize)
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
            if let Width::Block(size) = arg.width {
                self.push_record(size);
            } else {
                self.push_rax();
            }
        }

        // Evaluate each record just once and save the value, not its address.
        // No register is filled until all nested calls and copies are done.
        let indirect = (!matches!(ast.expr(func), Expr::Function(_))).then_some((
            func,
            ArgReg::Callee,
            Width::Pointer,
        ));
        let registers = args
            .iter()
            .filter_map(|a| Some((a.id, ArgReg::at(a.width, a.register?), a.width)));
        let mut last = None;
        for (arg, reg, width) in indirect.into_iter().chain(registers.clone().rev()) {
            if matches!(width, Width::Block(_)) || !is_simple(ast, arg) {
                if last.take().is_some() {
                    self.push_rax();
                }
                self.expr(ast, arg);
                if let Width::Block(size) = width {
                    self.push_record(size);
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
        for (arg, reg, width) in registers.chain(indirect) {
            if width.floating() {
                fp += 1;
            }
            if let Width::Block(_) = width {
                let ArgReg::Gp(first) = reg else {
                    unreachable!()
                };
                for i in 0..width.words() as usize {
                    self.pop(ARG_REGS[first as usize + i]);
                }
                continue;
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

        if variadic {
            if fp == 0 {
                self.asm.xor(Reg::Rax, Reg::Rax);
            } else {
                self.asm.mov_imm(Reg::Rax, fp);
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
        if width.floating() {
            self.asm.mov_from_xmm(Reg::Rax, 0, width.wide());
        } else if width != Width::Void {
            // The ABI leaves bits above the return type unspecified.
            self.asm.normalize(width);
        }
    }

    fn push_record(&mut self, size: u32) {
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
            Expr::VaArg(list, width) => {
                self.expr(ast, list);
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
}

// Offsets in the SysV va_list: two 32-bit cursors followed by two pointers.
const GP_OFFSET: u8 = 0;
const FP_OFFSET: u8 = 4;
const OVERFLOW: u8 = 8;
const SAVE_AREA: u8 = 16;

impl Asm {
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

    /// add dword/qword [rax + field], stride
    fn va_advance(&mut self, field: u8, stride: u8) {
        if field == OVERFLOW {
            self.code.push(0x48);
        }
        self.code.extend([0x83, 0x40, field, stride]);
    }
}
