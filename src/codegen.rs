//! Emits x86-64 machine code straight from the syntax tree, one function at
//! a time.
//!
//! Expressions leave pointers and aggregate addresses in `rax`, integers
//! in `eax` with the upper half clear. This lets conditions test all 64 bits
//! without knowing the type. Binary operators use `rcx` for the right operand;
//! when both need computing, one waits on the stack meanwhile.
//! Extended values travel in xmm0 as raw bits between x87 operations.

use std::ops::Range;

use crate::ast::{
    Abi, Ast, BinaryOp, Data, DataRef, Expr, ExprId, FuncId, Function, REGISTER_ARGS, ResultValue,
    Slot, Stmt, StmtId, StmtList, UnaryOp, Width,
};
use crate::diag::Error;

/// Machine code for a whole program, ready to be wrapped in an executable.
pub struct Image {
    pub code: Vec<u8>,
    /// Offset in `code` where execution starts.
    pub entry: usize,
    pub data: Data,
    /// Absolute addresses in `code` to fill in once the data segment is placed.
    pub addresses: Vec<(usize, DataRef)>,
    pub functions: Vec<Option<Range<usize>>>,
}

/// Largest record copied with plain moves. `rep movsb` is shorter but slow
/// to start, which dominates when small records are passed by value.
const INLINE_COPY: u32 = 64;

/// Linux system call number of `exit_group`.
const SYS_EXIT_GROUP: i32 = 231;

mod abi;
mod cache;
mod edits;
mod unused;

pub use cache::{Cache, Cached, current_cache};

/// The integer argument registers, in order.
const ARG_REGS: [Reg; REGISTER_ARGS as usize] =
    [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::Rcx, Reg::R8, Reg::R9];

pub struct Codegen {
    asm: Asm,
    recording: Option<cache::Recording>,
    /// Byte range of each function defined so far, by id.
    funcs: Vec<Option<Range<usize>>>,
    /// Calls to fill in at the end: where the displacement is, and the callee.
    calls: Vec<(usize, FuncId)>,
    /// With -g, where each statement's code starts and its source position.
    pub lines: Vec<(usize, u32)>,
    /// Set when some jump or call cannot reach its target.
    too_large: bool,

    // State of the function being generated.
    /// Offset of each label, once it is placed.
    labels: Vec<Option<usize>>,
    /// Jumps to fill in at the end of the function.
    jumps: Vec<(usize, Label)>,
    label_offsets: crate::hash::HashMap<u32, (FuncId, u32)>,
    loops: Vec<Loop>,
    result: ResultValue,
    va_start: Option<abi::VaStart>,
    /// Number of 8-byte values pushed on the stack and not yet popped.
    pushed: usize,
    alloca_floor: Option<Slot>,
}

#[derive(Clone, Copy)]
struct Label(u32);

/// A switch supplies a new `break` target but inherits `continue`.
struct Loop {
    break_to: Label,
    continue_to: Option<Label>,
}

impl Codegen {
    pub fn new() -> Self {
        Codegen {
            asm: Asm::default(),
            recording: None,
            funcs: Vec::new(),
            calls: Vec::new(),
            lines: Vec::new(),
            too_large: false,
            labels: Vec::new(),
            jumps: Vec::new(),
            label_offsets: Default::default(),
            loops: Vec::new(),
            result: ResultValue {
                abi: Abi {
                    width: Width::Void,
                    classes: [crate::ast::AbiClass::Empty; 2],
                    align16: false,
                },
                slot: 0,
            },
            va_start: None,
            pushed: 0,
            alloca_floor: None,
        }
    }

    pub fn function(
        &mut self,
        func: &Function,
        ast: &Ast,
        parser: &crate::parser::Parser,
        cache: Option<&mut Cache<'_>>,
    ) {
        use crate::stats::Metric;

        let start = self.asm.code.len();

        if let Some(cache) = cache {
            cache.function(self, func, ast, parser);
        } else {
            Metric::Codegen.time(|| self.generate(func, ast));
        }
        self.record_function(func.id, start);
        // Generated and reused code both end with the offsets of labels.
        let count = ast.label_references.len();
        let table = self.asm.code.len() - 4 * count;
        for (i, &(reference, _)) in ast.label_references.iter().enumerate() {
            let at = table + 4 * i;
            let offset = u32::from_le_bytes(self.asm.code[at..at + 4].try_into().unwrap());
            self.label_offsets.insert(reference, (func.id, offset));
        }
    }

    // Static objects refer to a label relative to its function. An inline
    // function without an external definition has no code to refer to.
    fn resolve_labels(&self, data: &mut Data) {
        for pointers in [&mut data.pointers, &mut data.thread.pointers] {
            pointers.retain_mut(|(_, target, addend)| {
                if let DataRef::Label(reference) = *target {
                    let Some(&(func, offset)) = self.label_offsets.get(&reference) else {
                        return false;
                    };
                    *target = DataRef::Function(func);
                    *addend += i64::from(offset);
                }
                true
            });
        }
    }

    fn record_function(&mut self, id: FuncId, start: usize) {
        let index = id.0 as usize;
        if self.funcs.len() <= index {
            self.funcs.resize(index + 1, None);
        }
        self.funcs[index] = Some(start..self.asm.code.len());
    }

    fn generate(&mut self, func: &Function, ast: &Ast) {
        self.line(ast.positions.function.map(|(name, _)| name));
        let start = self.asm.code.len();
        self.prologue(func);
        self.alloca_floor = ast.has_alloca.then(|| -(func.frame_size as Slot) - 8);
        if let Some(slot) = self.alloca_floor {
            self.asm.sub_rsp(16);
            self.asm.store(Mem::Slot(slot), Width::Pointer, Reg::Rsp);
        }

        // Reserve the parser's labels before allocating internal ones.
        self.labels.resize(ast.label_count as usize, None);
        let body = ast.stmt_list(func.body);
        for &stmt in body {
            self.stmt(ast, stmt);
        }
        let ends_with_return = body
            .last()
            .is_some_and(|&last| matches!(ast.stmt(last), Stmt::Return(_)));
        if !ends_with_return {
            self.line(ast.positions.function.map(|(_, end)| end));
            // Running off the end of main returns 0 (C11 5.1.2.2.3). For any
            // other function the caller may not use the value.
            if func.name == "main" {
                self.asm.xor(Reg::Rax, Reg::Rax);
            }
            self.asm.leave();
            self.asm.ret();
        }

        while let Some((at, label)) = self.jumps.pop() {
            let target = self.labels[label.0 as usize].expect("every label is placed");
            self.patch(at, target);
        }
        for &(_, label) in &ast.label_references {
            let target = self.labels[label as usize].expect("every label is placed");
            let offset = (target - start) as u32;
            self.asm.code.extend(offset.to_le_bytes());
        }
        self.labels.clear();
        debug_assert!(self.loops.is_empty() && self.pushed == 0);
    }

    /// Call after the last function. `main` must have been generated.
    pub fn finish(mut self, main: FuncId, mut data: Data) -> Result<Image, Error> {
        self.resolve_labels(&mut data);
        // Only a standalone executable needs its own entry point. The kernel
        // starts us with an aligned stack and no outer stack frame.
        let entry = self.asm.code.len();
        self.asm.xor(Reg::Rbp, Reg::Rbp);
        let main_call = self.asm.call();
        self.asm.mov(Reg::Rdi, Reg::Rax);
        self.asm.mov_imm(Reg::Rax, SYS_EXIT_GROUP);
        self.asm.syscall();

        self.calls.push((main_call, main));
        for (at, func) in std::mem::take(&mut self.calls) {
            let target = self.funcs[func.0 as usize]
                .as_ref()
                .expect("every called function is defined");
            self.patch(at, target.start);
        }
        self.check_size()?;
        Ok(Image {
            code: self.asm.code,
            entry,
            data,
            addresses: self.asm.addresses,
            functions: self.funcs,
        })
    }

    /// Keep calls and addresses for the linker, including references to
    /// definitions in other translation units.
    pub fn object(
        self,
        mut data: Data,
        names: &[&str],
        globals: &[(&str, DataRef, u32)],
        lines: Option<&crate::dwarf::Lines>,
    ) -> Result<Vec<u8>, Error> {
        self.check_size()?;
        self.resolve_labels(&mut data);
        crate::object::relocatable(
            self.asm.code,
            &self.funcs,
            &self.calls,
            &self.asm.addresses,
            data,
            names,
            globals,
            lines,
        )
    }

    fn check_size(&self) -> Result<(), Error> {
        if self.too_large {
            return Err(Error::global(
                "program is too large: more than 2 GiB of code",
            ));
        }
        Ok(())
    }

    /// Fills in the 4-byte displacement at `at` so that it reaches `target`.
    fn patch(&mut self, at: usize, target: usize) {
        // The displacement counts from the end of the field.
        let rel = target as i64 - (at as i64 + 4);
        let Ok(rel) = i32::try_from(rel) else {
            self.too_large = true;
            return;
        };
        self.asm.code[at..at + 4].copy_from_slice(&rel.to_le_bytes());
    }

    /// The code from here on belongs to the source at `pos`. A statement
    /// without code leaves no trace in the table.
    #[inline]
    fn line(&mut self, pos: Option<u32>) {
        let Some(pos) = pos else { return };
        let at = self.asm.code.len();
        match self.lines.last_mut() {
            Some(last) if last.0 == at => last.1 = pos,
            _ => self.lines.push((at, pos)),
        }
    }

    // Labels and jumps

    fn new_label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len() as u32 - 1)
    }

    /// Puts `label` at the current position.
    fn place(&mut self, label: Label) {
        self.labels[label.0 as usize] = Some(self.asm.code.len());
    }

    fn jump(&mut self, to: Label) {
        let at = self.asm.jmp();
        self.jumps.push((at, to));
    }

    fn jump_if(&mut self, cond: Cond, to: Label) {
        let at = self.asm.jcc(cond);
        self.jumps.push((at, to));
    }

    // Statements

    fn stmt(&mut self, ast: &Ast, id: StmtId) {
        self.line(ast.positions.stmt(id));
        match ast.stmt(id) {
            Stmt::Empty => {}
            Stmt::ArraySize {
                count,
                stride,
                size,
            } => {
                self.operands(ast, count, stride);
                self.asm.array_size();
                self.asm.store(Mem::Slot(size), Width::ULong, Reg::Rax);
            }
            Stmt::Allocate { size, address } => {
                // Both the previous stack pointer and the new array base
                // live in the fixed frame, above any dynamic allocations.
                self.asm
                    .store(Mem::Slot(address + 8), Width::Pointer, Reg::Rsp);
                self.asm.load(Reg::Rax, Mem::Slot(size), Width::ULong);
                self.asm.allocate_array();
                self.asm.store(Mem::Slot(address), Width::Pointer, Reg::Rsp);
            }
            Stmt::Restore(slot) => {
                if let Some(floor) = self.alloca_floor {
                    // A later alloca pins the VLA storage above it until
                    // return. Never restore past that allocation.
                    self.asm.load(Reg::Rax, Mem::Slot(slot), Width::Pointer);
                    self.asm.load(Reg::Rcx, Mem::Slot(floor), Width::Pointer);
                    self.asm.min_pointer();
                    self.asm.mov64(Reg::Rsp, Reg::Rax);
                } else {
                    self.asm.load(Reg::Rsp, Mem::Slot(slot), Width::Pointer);
                }
            }
            Stmt::Zero(slot, size) => {
                self.asm.address(Reg::Rdi, Mem::Slot(slot));
                self.asm.mov_imm(Reg::Rcx, size as i32);
                self.asm.xor(Reg::Rax, Reg::Rax);
                self.asm.rep_stosb();
            }
            Stmt::Expr(value) => self.expr(ast, value),
            Stmt::Return(value) => {
                self.expr(ast, value);
                self.return_value();
                self.asm.leave();
                self.asm.ret();
            }
            Stmt::Block(items) => {
                for &item in ast.stmt_list(items) {
                    self.stmt(ast, item);
                }
            }
            Stmt::If(cond, then, None) => {
                let end = self.new_label();
                self.branch(ast, cond, false, end);
                self.stmt(ast, then);
                self.place(end);
            }
            Stmt::If(cond, then, Some(otherwise)) => {
                let else_part = self.new_label();
                let end = self.new_label();
                self.branch(ast, cond, false, else_part);
                self.stmt(ast, then);
                self.jump(end);
                self.place(else_part);
                self.stmt(ast, otherwise);
                self.place(end);
            }
            Stmt::While(cond, body) => {
                let top = self.new_label();
                let end = self.new_label();
                self.place(top);
                self.branch(ast, cond, false, end);
                self.loop_body(ast, body, end, Some(top));
                // A jump past the end of the body lands here. It must not
                // look like a part of the last statement.
                self.line(ast.positions.stmt(id));
                self.jump(top);
                self.place(end);
            }
            Stmt::DoWhile(body, cond) => {
                let top = self.new_label();
                let check = self.new_label();
                let end = self.new_label();
                self.place(top);
                self.loop_body(ast, body, end, Some(check));
                self.place(check);
                self.line(ast.positions.expr(cond));
                self.branch(ast, cond, true, top);
                self.place(end);
            }
            Stmt::For {
                init,
                cond,
                step,
                body,
            } => {
                let top = self.new_label();
                let next = self.new_label();
                let end = self.new_label();
                if let Some(init) = init {
                    self.stmt(ast, init);
                }
                self.place(top);
                if let Some(cond) = cond {
                    self.line(ast.positions.expr(cond));
                    self.branch(ast, cond, false, end);
                }
                self.loop_body(ast, body, end, Some(next));
                self.place(next);
                self.line(ast.positions.stmt(id));
                if let Some(step) = step {
                    self.line(ast.positions.expr(step));
                    self.expr(ast, step);
                }
                self.jump(top);
                self.place(end);
            }
            Stmt::Switch {
                value,
                body,
                mut cases,
                default,
            } => {
                let end = self.new_label();
                self.expr(ast, value);
                while let Some(index) = cases {
                    let case = &ast.cases[index as usize];
                    self.asm.mov_bits(Reg::Rcx, case.value);
                    if case.span == 0 {
                        self.asm.cmp(Reg::Rax, Reg::Rcx, true);
                        self.jump_if(Cond::Equal, Label(case.label));
                    } else {
                        // Values below the range wrap around to large ones.
                        self.asm.mov64(Reg::Rdx, Reg::Rax);
                        self.asm.sub(Reg::Rdx, Reg::Rcx, case.wide);
                        self.asm.mov_bits(Reg::Rcx, case.span);
                        self.asm.cmp(Reg::Rdx, Reg::Rcx, true);
                        self.jump_if(Cond::BelowOrEqual, Label(case.label));
                    }
                    cases = case.next;
                }
                self.jump(default.map_or(end, Label));
                self.loop_body(ast, body, end, None);
                self.place(end);
            }
            Stmt::Label(label, body) => {
                self.place(Label(label));
                self.stmt(ast, body);
            }
            Stmt::Goto(label) => self.jump(Label(label)),
            Stmt::GotoAddress(target) => {
                self.expr(ast, target);
                self.asm.code.extend([0xFF, 0xE0]); // jmp rax
            }
            Stmt::Break => {
                let to = self
                    .loops
                    .last()
                    .expect("break is inside a loop or switch")
                    .break_to;
                self.jump(to);
            }
            Stmt::Continue => {
                let to = self
                    .loops
                    .last()
                    .and_then(|scope| scope.continue_to)
                    .expect("continue is inside a loop");
                self.jump(to);
            }
        }
    }

    fn loop_body(&mut self, ast: &Ast, body: StmtId, break_to: Label, continue_to: Option<Label>) {
        self.loops.push(Loop {
            break_to,
            continue_to: continue_to.or_else(|| self.loops.last()?.continue_to),
        });
        self.stmt(ast, body);
        self.loops.pop();
    }

    // Expressions

    fn expr(&mut self, ast: &Ast, id: ExprId) {
        match ast.expr(id) {
            Expr::Int(_)
            | Expr::Number(..)
            | Expr::Function(_)
            | Expr::Local(..)
            | Expr::Global(..) => self.load_simple(ast, Reg::Rax, id),
            Expr::Extended(n) => self.asm.extended_literal(n),
            Expr::Alloca(size) => {
                self.expr(ast, size);
                // Pending operands and arguments must stay at the top
                // of the stack. Copy forward since the ranges can overlap.
                self.asm.mov64(Reg::Rsi, Reg::Rsp);
                self.asm.allocate_array();
                self.asm.mov64(Reg::Rdi, Reg::Rsp);
                if self.pushed != 0 {
                    self.asm.mov_imm(Reg::Rcx, (self.pushed * 8) as i32);
                    self.asm.rep_movsb();
                }
                self.asm.mov64(Reg::Rax, Reg::Rdi);
                self.asm.store(
                    Mem::Slot(self.alloca_floor.unwrap()),
                    Width::Pointer,
                    Reg::Rax,
                );
            }
            Expr::Sequence(stmts, value) => {
                self.sequence(ast, stmts);
                self.expr(ast, value);
            }
            // Aligned integer loads are atomic on x86-64, including for
            // seq_cst when all seq_cst stores use a locked instruction.
            Expr::Deref(address, width) | Expr::AtomicLoad(address, width) => {
                self.expr(ast, address);
                self.asm.load(Reg::Rax, Mem::Indirect(Reg::Rax), width);
            }
            Expr::CompareExchange(address, expected, desired, width) => {
                self.expr(ast, expected);
                self.push_rax();
                self.operands(ast, desired, address);
                self.pop(Reg::Rdi);
                self.asm.mov64(Reg::Rdx, Reg::Rax);
                self.asm.load(Reg::Rax, Mem::Indirect(Reg::Rdi), width);
                self.asm.lock_cmpxchg(width);
                // mov preserves the comparison flags used by sete.
                let success = self.new_label();
                self.jump_if(Cond::Equal, success);
                self.asm.store(Mem::Indirect(Reg::Rdi), width, Reg::Rax);
                self.place(success);
                self.asm.set_eax(Cond::Equal);
            }
            Expr::CompareSwap {
                address,
                old,
                new,
                width,
                success,
            } => {
                self.expr(ast, old);
                self.push_rax();
                self.operands(ast, new, address);
                self.asm.mov64(Reg::Rdx, Reg::Rax);
                self.pop(Reg::Rax);
                self.asm.lock_cmpxchg(width);
                if success {
                    self.asm.set_eax(Cond::Equal);
                } else {
                    self.asm.normalize(width);
                }
            }
            Expr::Fence => self.asm.mfence(),
            Expr::Overflow {
                op,
                left,
                right,
                signed,
                result,
                width,
            } => {
                self.expr(ast, result);
                self.push_rax();
                self.operands(ast, left, right);
                self.pop(Reg::Rdi);
                self.asm.overflow(op, signed, width);
            }
            Expr::Trap => self.asm.code.extend([0x0F, 0x0B]), // ud2
            Expr::Pause => self.asm.code.extend([0xF3, 0x90]),
            Expr::Thread(symbol) => {
                let at = self.asm.thread_address();
                self.asm.addresses.push((at, DataRef::Thread(symbol)));
                if let Some(recording) = &mut self.recording {
                    recording.address(at, id);
                }
            }
            Expr::LabelAddress(label, _) => {
                self.asm.code.extend([0x48, 0x8D, 0x05]); // lea rax, [rip + label]
                self.jumps.push((self.asm.code.len(), Label(label)));
                self.asm.code.extend([0; 4]);
            }
            Expr::FrameAddress => self.asm.mov64(Reg::Rax, Reg::Rbp),
            Expr::AtomicUpdate(op, address, value, width) => {
                self.operands(ast, value, address);
                self.asm.atomic_update(op, width);
            }
            Expr::Address(target) => {
                let (mem, _) = self.target(ast, target, Reg::Rax);
                self.asm.address(Reg::Rax, mem);
            }
            Expr::Cast(value, from, to) => {
                self.expr(ast, value);
                self.asm.cast(from, to);
            }
            Expr::Unary(op, operand, width) => {
                self.expr(ast, operand);
                match op {
                    UnaryOp::Plus => {}
                    UnaryOp::ByteSwap => self.asm.byte_swap(width),
                    UnaryOp::ClzLong => self.asm.clz_long(),
                    UnaryOp::CtzLong => self.asm.ctz_long(),
                    UnaryOp::FfsLong => self.asm.ffs_long(),
                    UnaryOp::PopCount => self.asm.popcount(),
                    UnaryOp::Negate if width == Width::LongDouble => self.asm.negate_extended(),
                    UnaryOp::Negate if width.floating() => self.asm.flip_sign(width.wide()),
                    UnaryOp::Negate => self.asm.neg(width.wide()),
                    UnaryOp::BitNot => self.asm.not(width.wide()),
                    UnaryOp::LogicalNot => {
                        self.asm.test_value(width);
                        self.asm.set_eax(Cond::Equal);
                    }
                }
            }
            Expr::Binary(op, left, right, Width::LongDouble) => {
                self.expr(ast, right);
                self.push_extended();
                self.expr(ast, left);
                self.extended_binary(op);
            }
            Expr::Binary(op, left, right, width) => {
                // Keep the literal across the recursive call so we only
                // have to dispatch on the right operand once.
                if let Expr::Int(value) = ast.expr(right) {
                    self.expr(ast, left);
                    self.asm.mov_int(Reg::Rcx, value);
                } else {
                    self.operands(ast, left, right);
                }
                self.binary_op(op, width);
            }
            Expr::LogicalAnd(..) | Expr::LogicalOr(..) => {
                let is_false = self.new_label();
                let end = self.new_label();
                self.branch(ast, id, false, is_false);
                self.asm.mov_imm(Reg::Rax, 1);
                self.jump(end);
                self.place(is_false);
                self.asm.xor(Reg::Rax, Reg::Rax);
                self.place(end);
            }
            Expr::Conditional(cond, then, otherwise) => {
                let else_part = self.new_label();
                let end = self.new_label();
                self.branch(ast, cond, false, else_part);
                self.expr(ast, then);
                self.jump(end);
                self.place(else_part);
                self.expr(ast, otherwise);
                self.place(end);
            }
            Expr::Assign(target, value, Width::LongDouble) => {
                let (mem, _) = self.target(ast, target, Reg::Rax);
                if matches!(mem, Mem::Indirect(_)) {
                    self.push_rax();
                }
                self.expr(ast, value);
                let dest = if matches!(mem, Mem::Indirect(_)) {
                    self.pop(Reg::Rdi);
                    Mem::Indirect(Reg::Rdi)
                } else {
                    mem
                };
                self.asm.store(dest, Width::LongDouble, Reg::Rax);
            }
            Expr::Assign(target, value, _) => self.assign(ast, target, None, value),
            Expr::AssignOp(op, target, value, Width::LongDouble) => {
                self.expr(ast, value);
                self.push_extended();
                let (mem, width) = self.target(ast, target, Reg::Rdi);
                self.asm.prepare_store(mem, width, true);
                self.asm.cast(width, Width::LongDouble);
                self.extended_binary(op);
                self.asm.cast(Width::LongDouble, width);
                self.asm.store(mem, width, Reg::Rax);
            }
            Expr::AssignOp(op, target, value, common) => {
                self.assign(ast, target, Some((op, common)), value)
            }
            Expr::Increment {
                target,
                delta,
                stride,
                postfix,
            } => {
                let (mem, width) = self.target(ast, target, Reg::Rdi);
                self.asm.prepare_store(mem, width, true);
                if width == Width::LongDouble {
                    self.asm.increment_extended(mem, delta, postfix);
                    return;
                }
                if postfix {
                    self.asm.mov64(Reg::Rsi, Reg::Rax);
                }
                if let Some(slot) = stride {
                    self.asm.load(Reg::Rcx, Mem::Slot(slot), Width::Long);
                    if delta > 0 {
                        self.asm.add64(Reg::Rax, Reg::Rcx);
                    } else {
                        self.asm.sub64(Reg::Rax, Reg::Rcx);
                    }
                } else if width.floating() {
                    let step = if width == Width::Float {
                        u64::from((delta as f32).to_bits())
                    } else {
                        f64::from(delta).to_bits()
                    };
                    self.asm.mov_bits(Reg::Rcx, step);
                    self.asm.float_binary(BinaryOp::Add, width);
                } else {
                    let wide = width.scalar().wide();
                    self.asm.add_imm(Reg::Rax, delta, wide);
                    self.asm
                        .cast(if wide { Width::Long } else { Width::Int }, width);
                }
                self.asm.store(mem, width, Reg::Rax);
                if postfix {
                    self.asm.mov64(Reg::Rax, Reg::Rsi);
                }
            }
            Expr::Call(func, args, result, variadic) => {
                self.call(ast, func, ast.expr_list(args), result, variadic);
            }
            Expr::VaStart(_) | Expr::VaArg(..) | Expr::VaCopy(..) | Expr::VaEnd(_) => {
                self.va_expr(ast, ast.expr(id));
            }
            Expr::Comma(left, right) => {
                self.expr(ast, left);
                self.expr(ast, right);
            }
        }
    }

    fn sequence(&mut self, ast: &Ast, stmts: StmtList) {
        let line = self.lines.last().map(|&(_, pos)| pos);
        for &stmt in ast.stmt_list(stmts) {
            self.stmt(ast, stmt);
        }
        // The rest of the expression is back on the line it started on.
        if line != self.lines.last().map(|&(_, pos)| pos) {
            self.line(line);
        }
    }

    /// Keep a computed address in `reg` so a read-modify-write never
    /// evaluates a dereference or compound literal twice.
    fn target(&mut self, ast: &Ast, id: ExprId, reg: Reg) -> (Mem, Width) {
        match ast.expr(id) {
            Expr::Sequence(stmts, value) => {
                self.sequence(ast, stmts);
                self.target(ast, value, reg)
            }
            Expr::Function(func) => {
                self.data_address(reg, DataRef::Function(func), id);
                (Mem::Indirect(reg), Width::Pointer)
            }
            Expr::Local(slot, width) => (Mem::Slot(slot), width),
            Expr::Global(data, width) => {
                self.data_address(reg, data, id);
                (Mem::Indirect(reg), width)
            }
            Expr::Deref(address, width) => {
                self.expr(ast, address);
                if reg != Reg::Rax {
                    self.asm.mov64(reg, Reg::Rax);
                }
                (Mem::Indirect(reg), width)
            }
            _ => unreachable!("not an lvalue"),
        }
    }

    fn assign(&mut self, ast: &Ast, target: ExprId, op: Option<(BinaryOp, Width)>, value: ExprId) {
        let rhs = if op.is_some() { Reg::Rcx } else { Reg::Rax };
        let (mem, width) = if is_simple(ast, value) {
            let place = self.target(ast, target, Reg::Rdi);
            self.load_simple(ast, rhs, value);
            place
        } else {
            self.expr(ast, value);
            let save = matches!(ast.expr(target), Expr::Deref(..) | Expr::Sequence(..));
            if save {
                self.push_rax();
            }
            let place = self.target(ast, target, Reg::Rdi);
            if save {
                self.pop(rhs);
            } else if rhs != Reg::Rax {
                self.asm.mov64(rhs, Reg::Rax);
            }
            place
        };
        self.asm.prepare_store(mem, width, op.is_some());
        if let Some((op, common)) = op {
            self.asm.cast(width, common);
            self.binary_op(op, common.scalar());
            self.asm.cast(common.scalar(), width);
        } else if let Width::Bits(_) = width {
            // Conversion to the declared type alone doesn't limit the
            // assignment expression to the width of the field.
            self.asm.normalize(width);
        }
        if let Width::Block(size) = width {
            self.asm.mov64(Reg::Rsi, Reg::Rax);
            self.asm.address(Reg::Rdi, mem);
            // The copy may advance both addresses, but assignment yields the
            // destination. Exact self-assignment also works without a check.
            self.asm.mov64(Reg::Rax, Reg::Rdi);
            self.asm.copy_block(size);
        } else {
            self.asm.store(mem, width, Reg::Rax);
        }
    }

    /// Computes `left` into `rax` and `right` into `rcx`.
    fn operands(&mut self, ast: &Ast, left: ExprId, right: ExprId) {
        if is_simple(ast, right) {
            if is_simple(ast, left) {
                self.load_simple(ast, Reg::Rax, left);
            } else {
                self.expr(ast, left);
            }
            self.load_simple(ast, Reg::Rcx, right);
        } else if is_simple(ast, left) {
            self.expr(ast, right);
            self.asm.mov64(Reg::Rcx, Reg::Rax);
            self.load_simple(ast, Reg::Rax, left);
        } else {
            self.expr(ast, left);
            self.push_rax();
            self.expr(ast, right);
            self.asm.mov64(Reg::Rcx, Reg::Rax);
            self.pop(Reg::Rax);
        }
    }

    fn data_address(&mut self, reg: Reg, data: DataRef, id: ExprId) {
        let at = self.asm.data_address(reg);
        self.asm.addresses.push((at, data));
        if let Some(recording) = &mut self.recording {
            recording.address(at, id);
        }
    }

    /// Loads a constant or a variable into `reg`, touching nothing else.
    /// Inlining lets the caller specialise for a known destination register
    /// and reuse the expression it just matched.
    #[inline(always)]
    fn load_simple(&mut self, ast: &Ast, reg: Reg, id: ExprId) {
        match ast.expr(id) {
            Expr::Int(value) => self.asm.mov_int(reg, value),
            Expr::Number(value, width) => {
                self.asm.mov_bits(
                    reg,
                    if width.wide() {
                        value
                    } else {
                        value & 0xffff_ffff
                    },
                );
            }
            Expr::Function(func) => self.data_address(reg, DataRef::Function(func), id),
            // The common 32-bit local load needs no extension or bit
            // extraction. Both the opcode and register are known here.
            Expr::Local(slot, Width::Int | Width::UInt) => {
                self.asm.op_mem(0x8B, reg, Mem::Slot(slot), false);
            }
            Expr::Local(slot, width) => self.asm.load(reg, Mem::Slot(slot), width),
            Expr::Global(data, width) => {
                self.data_address(reg, data, id);
                self.asm.load(reg, Mem::Indirect(reg), width);
            }
            _ => unreachable!("not a constant or a variable"),
        }
    }

    /// Applies `op` to `rax` and `rcx`, leaving the result in `rax`.
    fn binary_op(&mut self, op: BinaryOp, width: Width) {
        if width.floating() {
            self.asm.float_binary(op, width);
            return;
        }
        let (rax, rcx) = (Reg::Rax, Reg::Rcx);
        let wide = width.wide();
        match op {
            BinaryOp::Add => self.asm.add(rax, rcx, wide),
            BinaryOp::Sub => self.asm.sub(rax, rcx, wide),
            BinaryOp::Mul => self.asm.imul(wide),
            BinaryOp::Div | BinaryOp::Rem => {
                self.asm.divide(wide, width.unsigned());
                if op == BinaryOp::Rem {
                    self.asm.mov64(rax, Reg::Rdx);
                }
            }
            BinaryOp::Shl => self.asm.shl_cl(wide),
            BinaryOp::Shr => self.asm.shr_cl(wide, width.unsigned()),
            BinaryOp::BitAnd => self.asm.and(rax, rcx, wide),
            BinaryOp::BitOr => self.asm.or(rax, rcx, wide),
            BinaryOp::BitXor => self.asm.bit_xor(rax, rcx, wide),
            BinaryOp::PtrAdd(stride) | BinaryOp::PtrSub(stride) => {
                if stride != 1 {
                    self.asm.scale_rcx(stride);
                }
                if matches!(op, BinaryOp::PtrAdd(_)) {
                    self.asm.add64(rax, rcx);
                } else {
                    self.asm.sub64(rax, rcx);
                }
            }
            BinaryOp::PtrDiff(stride) => {
                self.asm.sub64(rax, rcx);
                if stride != 1 {
                    self.asm.mov_imm(rcx, stride as i32);
                    self.asm.divide(true, false);
                }
            }
            _ => {
                let cond = comparison(op, width).expect("op is a comparison");
                self.asm.cmp(rax, rcx, wide);
                self.asm.set_eax(cond);
            }
        }
    }

    /// Jumps to `target` if the truth of `cond` equals `when`, and falls
    /// through otherwise. Comparisons and logical operators become jumps
    /// directly, without first making a 0 or 1.
    fn branch(&mut self, ast: &Ast, cond: ExprId, when: bool, target: Label) {
        match ast.expr(cond) {
            Expr::Int(value) => {
                if (value != 0) == when {
                    self.jump(target);
                }
            }
            Expr::Unary(UnaryOp::LogicalNot, operand, width) if !width.floating() => {
                self.branch(ast, operand, !when, target);
            }
            Expr::Binary(op, left, right, width)
                if !width.floating() && comparison(op, width).is_some() =>
            {
                let holds = comparison(op, width).expect("checked by the guard");
                self.operands(ast, left, right);
                self.asm.cmp(Reg::Rax, Reg::Rcx, width.wide());
                self.jump_if(if when { holds } else { holds.negated() }, target);
            }
            // `a && b` is false as soon as one side is; `a || b` is true as
            // soon as one side is. For the opposite outcome both sides must
            // agree, so the first may only skip the second.
            Expr::LogicalAnd(left, right) if !when => {
                self.branch(ast, left, false, target);
                self.branch(ast, right, false, target);
            }
            Expr::LogicalOr(left, right) if when => {
                self.branch(ast, left, true, target);
                self.branch(ast, right, true, target);
            }
            Expr::LogicalAnd(left, right) => {
                let skip = self.new_label();
                self.branch(ast, left, false, skip);
                self.branch(ast, right, true, target);
                self.place(skip);
            }
            Expr::LogicalOr(left, right) => {
                let skip = self.new_label();
                self.branch(ast, left, true, skip);
                self.branch(ast, right, false, target);
                self.place(skip);
            }
            _ => {
                self.expr(ast, cond);
                self.asm.test(Reg::Rax, Reg::Rax);
                self.jump_if(if when { Cond::NotEqual } else { Cond::Equal }, target);
            }
        }
    }

    fn push_rax(&mut self) {
        self.asm.push(Reg::Rax);
        self.pushed += 1;
    }

    fn pop(&mut self, reg: Reg) {
        self.asm.pop(reg);
        self.pushed -= 1;
    }
}

/// Whether the expression is a constant or a variable: something that can be
/// loaded into any register at any time without disturbing another.
fn is_simple(ast: &Ast, id: ExprId) -> bool {
    matches!(
        ast.expr(id),
        Expr::Int(_) | Expr::Number(..) | Expr::Function(_) | Expr::Local(..) | Expr::Global(..)
    )
}

fn comparison(op: BinaryOp, width: Width) -> Option<Cond> {
    Some(match op {
        BinaryOp::Eq | BinaryOp::PtrEq => Cond::Equal,
        BinaryOp::Ne | BinaryOp::PtrNe => Cond::NotEqual,
        BinaryOp::Lt | BinaryOp::PtrLt => {
            if width.unsigned() {
                Cond::Below
            } else {
                Cond::Less
            }
        }
        BinaryOp::Le | BinaryOp::PtrLe => {
            if width.unsigned() {
                Cond::BelowOrEqual
            } else {
                Cond::LessOrEqual
            }
        }
        BinaryOp::Gt | BinaryOp::PtrGt => {
            if width.unsigned() {
                Cond::Above
            } else {
                Cond::Greater
            }
        }
        BinaryOp::Ge | BinaryOp::PtrGe => {
            if width.unsigned() {
                Cond::AboveOrEqual
            } else {
                Cond::GreaterOrEqual
            }
        }
        _ => return None,
    })
}

mod atomic;
mod integer;
mod numeric;
mod x87;

/// A register, by its number in the instruction encoding. Each method of
/// `Asm` says whether it uses the 64-bit register or its low 32 bits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reg {
    Rax = 0,
    Rcx = 1,
    Rdx = 2,
    Rsi = 6,
    Rdi = 7,
    Rsp = 4,
    Rbp = 5,
    R8 = 8,
    R9 = 9,
    R11 = 11,
}

impl Reg {
    /// The low three bits of the number, which go in the instruction itself.
    fn low(self) -> u8 {
        self as u8 & 7
    }

    /// Whether the register is one of r8 to r15, whose fourth bit goes in a
    /// REX prefix.
    fn is_extended(self) -> bool {
        self as u8 >= 8
    }
}

#[derive(Clone, Copy)]
enum Mem {
    Slot(Slot),
    Indirect(Reg),
}

/// A condition tested by `jcc` and `setcc`.
/// The value is the condition's number in the instruction encoding.
#[derive(Clone, Copy)]
enum Cond {
    Below = 0x2,
    AboveOrEqual = 0x3,
    BelowOrEqual = 0x6,
    Above = 0x7,
    Equal = 0x4,
    NotEqual = 0x5,
    Less = 0xC,
    GreaterOrEqual = 0xD,
    LessOrEqual = 0xE,
    Greater = 0xF,
}

impl Cond {
    fn negated(self) -> Cond {
        match self {
            Cond::Below => Cond::AboveOrEqual,
            Cond::AboveOrEqual => Cond::Below,
            Cond::Above => Cond::BelowOrEqual,
            Cond::BelowOrEqual => Cond::Above,
            Cond::Equal => Cond::NotEqual,
            Cond::NotEqual => Cond::Equal,
            Cond::Less => Cond::GreaterOrEqual,
            Cond::GreaterOrEqual => Cond::Less,
            Cond::LessOrEqual => Cond::Greater,
            Cond::Greater => Cond::LessOrEqual,
        }
    }
}

/// The instruction encoder. `wide` selects 64-bit rather than 32-bit operands.
#[derive(Default)]
struct Asm {
    code: Vec<u8>,
    addresses: Vec<(usize, DataRef)>,
}

impl Asm {
    fn rex(&mut self, wide: bool, rm: Reg, reg: Reg, byte_store: bool) {
        let prefix = 0x40
            | (u8::from(wide) << 3)
            | (u8::from(reg.is_extended()) << 2)
            | u8::from(rm.is_extended());
        // Without REX the encodings for sil and dil name dh and bh.
        if prefix != 0x40 || (byte_store && reg.low() >= 4) {
            self.code.push(prefix);
        }
    }

    fn op_reg_reg(&mut self, opcode: u8, rm: Reg, reg: Reg, wide: bool) {
        self.rex(wide, rm, reg, false);
        self.code
            .extend([opcode, 0xC0 | (reg.low() << 3) | rm.low()]);
    }

    // The opcode is known at each call site, so the prefix checks can
    // be resolved while compiling kqcc.
    #[inline(always)]
    fn op_mem(&mut self, opcode: u8, reg: Reg, mem: Mem, wide: bool) {
        let base = match mem {
            Mem::Slot(_) => Reg::Rbp,
            Mem::Indirect(base) => base,
        };
        self.rex(wide, base, reg, opcode == 0x88);
        if matches!(opcode, 0xBE | 0xBF | 0xB6 | 0xB7 | 0x10 | 0x11) {
            self.code.push(0x0F); // movsx, movzx or movups
        }
        let modrm = (reg.low() << 3) | base.low();
        match mem {
            Mem::Slot(slot) => match i8::try_from(slot) {
                Ok(short) => self.code.extend([opcode, 0x40 | modrm, short as u8]),
                Err(_) => {
                    let [a, b, c, d] = slot.to_le_bytes();
                    self.code.extend([opcode, 0x80 | modrm, a, b, c, d]);
                }
            },
            Mem::Indirect(_) => {
                debug_assert!(!matches!(base.low(), 4 | 5)); // would need SIB or displacement
                self.code.extend([opcode, modrm]);
            }
        }
    }

    fn mov(&mut self, dst: Reg, src: Reg) {
        self.op_reg_reg(0x89, dst, src, false);
    }

    fn mov64(&mut self, dst: Reg, src: Reg) {
        self.op_reg_reg(0x89, dst, src, true);
    }

    /// `mov reg, value`
    fn mov_imm(&mut self, reg: Reg, value: i32) {
        if reg.is_extended() {
            self.code.push(0x41);
        }
        let [a, b, c, d] = value.to_le_bytes();
        self.code.extend([0xB8 | reg.low(), a, b, c, d]);
    }

    fn mov_int(&mut self, reg: Reg, value: i32) {
        if value == 0 {
            self.xor(reg, reg);
        } else {
            self.mov_imm(reg, value);
        }
    }

    fn mov_bits(&mut self, reg: Reg, value: u64) {
        if let Ok(low) = u32::try_from(value) {
            self.mov_int(reg, low as i32);
        } else {
            self.code
                .extend([0x48 | u8::from(reg.is_extended()), 0xB8 | reg.low()]);
            self.code.extend(value.to_le_bytes());
        }
    }

    /// Use an absolute immediate: the offset of a global in BSS need not
    /// fit a signed 32-bit displacement from the instruction pointer.
    fn data_address(&mut self, reg: Reg) -> usize {
        self.code
            .extend([0x48 | u8::from(reg.is_extended()), 0xB8 | reg.low()]);
        let at = self.code.len();
        self.code.extend([0; 8]);
        at
    }

    /// The thread pointer plus the offset that the linker or the loader
    /// puts in a slot. Linkers only recognize this pair of instructions.
    fn thread_address(&mut self) -> usize {
        self.code.extend([0x64, 0x48, 0x8B, 0x04, 0x25, 0, 0, 0, 0]); // mov rax, fs:0
        self.code.extend([0x48, 0x03, 0x05, 0, 0, 0, 0]); // add rax, [rip + slot]
        self.code.len() - 4
    }

    fn address(&mut self, dst: Reg, mem: Mem) {
        match mem {
            Mem::Slot(_) => self.op_mem(0x8D, dst, mem, true),
            Mem::Indirect(base) if dst != base => self.mov64(dst, base),
            Mem::Indirect(_) => {}
        }
    }

    fn load(&mut self, reg: Reg, mem: Mem, width: Width) {
        match width {
            Width::LongDouble => self.load_extended(mem),
            Width::Char => self.op_mem(0xBE, reg, mem, false),
            Width::Bool | Width::UChar => self.op_mem(0xB6, reg, mem, false),
            Width::Short => self.op_mem(0xBF, reg, mem, false),
            Width::UShort => self.op_mem(0xB7, reg, mem, false),
            Width::Bits(field) => {
                self.load(reg, mem, Self::storage(field));
                self.extract(reg, field);
            }
            Width::Block(_) => self.address(reg, mem),
            Width::Void => unreachable!("void objects have no storage"),
            _ => self.op_mem(0x8B, reg, mem, width.wide()),
        }
    }

    fn store(&mut self, mem: Mem, width: Width, reg: Reg) {
        match width {
            Width::LongDouble => self.store_extended(mem),
            Width::Bool | Width::Char | Width::UChar => self.op_mem(0x88, reg, mem, false),
            Width::Short | Width::UShort => {
                self.code.push(0x66);
                self.op_mem(0x89, reg, mem, false);
            }
            Width::Bits(field) => self.store_field(mem, field, reg),
            Width::Block(_) => unreachable!("aggregate stores use copy_block"),
            Width::Void => unreachable!("void objects have no storage"),
            _ => self.op_mem(0x89, reg, mem, width.wide()),
        }
    }

    fn rep_stosb(&mut self) {
        self.code.extend([0xF3, 0xAA]);
    }

    /// Copies `size` bytes from [rsi] to [rdi]. Clobbers rcx, and rsi and rdi
    /// too when the block is large. Never touches a byte outside the block.
    fn copy_block(&mut self, size: u32) {
        if size > INLINE_COPY {
            self.mov_imm(Reg::Rcx, size as i32);
            self.rep_movsb();
            return;
        }
        let mut at = 0;
        while at < size {
            // Load into rcx, ecx, cx or cl, then store the same width.
            let (step, load, store): (u32, &[u8], &[u8]) = match size - at {
                8.. => (8, &[0x48, 0x8B], &[0x48, 0x89]),
                4.. => (4, &[0x8B], &[0x89]),
                2.. => (2, &[0x0F, 0xB7], &[0x66, 0x89]),
                _ => (1, &[0x0F, 0xB6], &[0x88]),
            };
            self.code.extend(load);
            self.code.extend([0x4E, at as u8]); // [rsi + at]
            self.code.extend(store);
            self.code.extend([0x4F, at as u8]); // [rdi + at]
            at += step;
        }
    }

    fn rep_movsb(&mut self) {
        self.code.extend([0xF3, 0xA4]);
    }

    fn scale_rcx(&mut self, stride: u32) {
        if let Ok(short) = i8::try_from(stride) {
            self.code.extend([0x48, 0x6B, 0xC9, short as u8]);
        } else {
            // A 64-bit imul would sign-extend a 32-bit immediate.
            self.mov_imm(Reg::Rdx, stride as i32);
            self.code.extend([0x48, 0x0F, 0xAF, 0xCA]);
        }
    }

    fn add(&mut self, dst: Reg, src: Reg, wide: bool) {
        self.op_reg_reg(0x01, dst, src, wide);
    }

    fn add64(&mut self, dst: Reg, src: Reg) {
        self.add(dst, src, true);
    }

    fn sub(&mut self, dst: Reg, src: Reg, wide: bool) {
        self.op_reg_reg(0x29, dst, src, wide);
    }

    fn sub64(&mut self, dst: Reg, src: Reg) {
        self.sub(dst, src, true);
    }

    fn and(&mut self, dst: Reg, src: Reg, wide: bool) {
        self.op_reg_reg(0x21, dst, src, wide);
    }

    fn or(&mut self, dst: Reg, src: Reg, wide: bool) {
        self.op_reg_reg(0x09, dst, src, wide);
    }

    fn bit_xor(&mut self, dst: Reg, src: Reg, wide: bool) {
        self.op_reg_reg(0x31, dst, src, wide);
    }

    fn xor(&mut self, dst: Reg, src: Reg) {
        self.bit_xor(dst, src, false);
    }

    fn cmp(&mut self, left: Reg, right: Reg, wide: bool) {
        self.op_reg_reg(0x39, left, right, wide);
    }

    fn test(&mut self, left: Reg, right: Reg) {
        self.op_reg_reg(0x85, left, right, true);
    }

    fn add_imm(&mut self, reg: Reg, value: i32, wide: bool) {
        debug_assert!(!reg.is_extended());
        if wide {
            self.code.push(0x48);
        }
        match i8::try_from(value) {
            Ok(short) => self.code.extend([0x83, 0xC0 | reg.low(), short as u8]),
            Err(_) => {
                self.code.extend([0x81, 0xC0 | reg.low()]);
                self.code.extend(value.to_le_bytes());
            }
        }
    }

    fn rex_w(&mut self, wide: bool) {
        if wide {
            self.code.push(0x48);
        }
    }

    fn imul(&mut self, wide: bool) {
        self.rex_w(wide);
        self.code.extend([0x0F, 0xAF, 0xC1]);
    }

    /// Extend the dividend into rdx:rax, then divide by rcx.
    #[inline]
    fn divide(&mut self, wide: bool, unsigned: bool) {
        if unsigned {
            self.xor(Reg::Rdx, Reg::Rdx);
        } else {
            self.rex_w(wide);
            self.code.push(0x99); // cdq or cqo
        }
        self.rex_w(wide);
        self.code.extend([0xF7, if unsigned { 0xF1 } else { 0xF9 }]);
    }

    fn byte_swap(&mut self, width: Width) {
        if width == Width::UShort {
            self.code.extend([0x86, 0xe0]); // xchg al, ah
        } else {
            self.rex_w(width.wide());
            self.code.extend([0x0f, 0xc8]); // bswap eax or rax
        }
    }

    fn clz_long(&mut self) {
        // Baseline x86-64 lacks LZCNT. BSR, like __builtin_clzl, leaves
        // the result undefined for zero. Otherwise the index is in 0..64.
        self.code.extend([0x48, 0x0F, 0xBD, 0xC0]); // bsr rax, rax
        self.code.extend([0x83, 0xF0, 63]); // xor eax, 63
    }

    fn neg(&mut self, wide: bool) {
        self.rex_w(wide);
        self.code.extend([0xF7, 0xD8]);
    }

    fn not(&mut self, wide: bool) {
        self.rex_w(wide);
        self.code.extend([0xF7, 0xD0]);
    }

    fn shl_cl(&mut self, wide: bool) {
        self.rex_w(wide);
        self.code.extend([0xD3, 0xE0]);
    }

    fn shr_cl(&mut self, wide: bool, unsigned: bool) {
        self.rex_w(wide);
        self.code.extend([0xD3, if unsigned { 0xE8 } else { 0xF8 }]);
    }

    /// Sets `eax` to 1 if `cond` holds and to 0 otherwise: `setcc al`, then
    /// `movzx eax, al`.
    fn set_eax(&mut self, cond: Cond) {
        self.code
            .extend([0x0F, 0x90 | cond as u8, 0xC0, 0x0F, 0xB6, 0xC0]);
    }

    /// `push reg`, all 64 bits.
    fn push(&mut self, reg: Reg) {
        if reg.is_extended() {
            self.code.push(0x41);
        }
        self.code.push(0x50 | reg.low());
    }

    /// `pop reg`, all 64 bits.
    fn pop(&mut self, reg: Reg) {
        if reg.is_extended() {
            self.code.push(0x41);
        }
        self.code.push(0x58 | reg.low());
    }

    fn mov_rbp_rsp(&mut self) {
        self.code.extend([0x48, 0x89, 0xE5]);
    }

    fn array_size(&mut self) {
        // Trap on a nonpositive bound or a product that cannot fit in
        // ptrdiff_t before it can wrap the stack pointer.
        self.test(Reg::Rax, Reg::Rax);
        self.code.extend([0x7F, 2, 0x0F, 0x0B]); // jg past ud2
        self.imul(true);
        self.code.extend([0x71, 2, 0x0F, 0x0B]); // jno past ud2
    }

    fn min_pointer(&mut self) {
        self.cmp(Reg::Rax, Reg::Rcx, true);
        self.code.extend([0x48, 0x0f, 0x47, 0xc1]); // cmova rax, rcx
    }

    fn allocate_array(&mut self) {
        // Round the allocation up, keeping sizeof and pointer strides exact.
        self.add_imm(Reg::Rax, 15, true);
        self.code.extend([0x73, 2, 0x0f, 0x0b]); // jnc past ud2 unless rounding overflowed
        self.code.extend([0x48, 0x83, 0xE0, 0xF0]); // and rax, -16
        self.sub64(Reg::Rsp, Reg::Rax);
        self.code.extend([0x73, 2, 0x0f, 0x0b]); // jnc past ud2 on a valid stack address
    }

    fn sub_rsp(&mut self, bytes: u32) {
        self.adjust_rsp(0xEC, bytes);
    }

    fn add_rsp(&mut self, bytes: u32) {
        self.adjust_rsp(0xC4, bytes);
    }

    /// `add rsp, bytes` or `sub rsp, bytes`, depending on `modrm`. The
    /// amount takes one byte in the instruction when it fits.
    fn adjust_rsp(&mut self, modrm: u8, bytes: u32) {
        match i8::try_from(bytes) {
            Ok(short) => self.code.extend([0x48, 0x83, modrm, short as u8]),
            Err(_) => {
                self.code.extend([0x48, 0x81, modrm]);
                self.code.extend(bytes.to_le_bytes());
            }
        }
    }

    /// `mov rsp, rbp` and `pop rbp` in one: undoes the function's prologue.
    fn leave(&mut self) {
        self.code.push(0xC9);
    }

    fn ret(&mut self) {
        self.code.push(0xC3);
    }

    fn syscall(&mut self) {
        self.code.extend([0x0F, 0x05]);
    }

    /// Emits a call with an empty displacement and returns where the
    /// displacement is, for `Codegen::patch`.
    fn call(&mut self) -> usize {
        self.code.extend([0xE8, 0, 0, 0, 0]);
        self.code.len() - 4
    }

    /// Emits a jump, like `call`.
    fn jmp(&mut self) -> usize {
        self.code.extend([0xE9, 0, 0, 0, 0]);
        self.code.len() - 4
    }

    /// Emits a conditional jump, like `call`.
    fn jcc(&mut self, cond: Cond) -> usize {
        self.code.extend([0x0F, 0x80 | cond as u8, 0, 0, 0, 0]);
        self.code.len() - 4
    }
}

/// At process entry argc and argv are on the stack. For hosted programs
/// the loader also passes its finalizer in rdx. Let libc initialize the
/// process and run exit handlers, including flushing buffered streams.
pub fn startup(main: u64, libc_start: Option<u64>) -> Vec<u8> {
    let mut asm = Asm::default();
    asm.xor(Reg::Rbp, Reg::Rbp);
    if let Some(start) = libc_start {
        asm.mov64(Reg::R9, Reg::Rdx);
        asm.pop(Reg::Rsi);
        asm.mov64(Reg::Rdx, Reg::Rsp);
        asm.push(Reg::Rsi);
        asm.xor(Reg::Rcx, Reg::Rcx);
        asm.xor(Reg::R8, Reg::R8);
        asm.push(Reg::Rax);
        asm.push(Reg::Rsp);
        asm.mov_bits(Reg::Rdi, main);
        asm.mov_bits(Reg::Rax, start);
        asm.call_reg(Reg::Rax);
    } else {
        asm.pop(Reg::Rdi);
        asm.mov64(Reg::Rsi, Reg::Rsp);
        asm.push(Reg::Rdi);
        asm.mov_bits(Reg::Rax, main);
        asm.call_reg(Reg::Rax);
        asm.mov(Reg::Rdi, Reg::Rax);
        asm.mov_imm(Reg::Rax, SYS_EXIT_GROUP);
        asm.syscall();
    }
    asm.code
}

impl Asm {
    fn jump_via_slot(&mut self) {
        self.code.extend([0xff, 0x25, 0, 0, 0, 0]);
    }
}

/// The linker fills the final disp32 once the writable segment is placed.
pub fn import_stub(atexit: bool) -> Vec<u8> {
    let mut asm = Asm::default();
    if atexit {
        // glibc provides atexit in libc_nonshared.a as this wrapper around
        // __cxa_atexit(callback, NULL, NULL).
        asm.xor(Reg::Rsi, Reg::Rsi);
        asm.xor(Reg::Rdx, Reg::Rdx);
    }
    asm.jump_via_slot();
    asm.code
}
