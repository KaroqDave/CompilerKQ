//! Emits x86-64 machine code straight from the syntax tree, one function at
//! a time.
//!
//! The scheme is the simplest that works. Every expression leaves its value
//! in `eax`. A binary operator computes its left operand into `eax` and its
//! right operand into `ecx`; when both need computing, the left one waits on
//! the stack meanwhile. Variables live in the stack frame and are addressed
//! from `rbp`.

use crate::ast::{
    Ast, BinaryOp, Expr, ExprId, FuncId, Function, INT_SIZE, REGISTER_ARGS, Slot, Stmt, StmtId,
    UnaryOp,
};
use crate::diag::Error;

/// Machine code for a whole program, ready to be wrapped in an executable.
pub struct Image {
    pub code: Vec<u8>,
    /// Offset in `code` where execution starts.
    pub entry: usize,
}

/// Linux system call number of `exit_group`.
const SYS_EXIT_GROUP: i32 = 231;

/// The registers that carry the first arguments of a call, in order.
const ARG_REGS: [Reg; REGISTER_ARGS as usize] =
    [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::Rcx, Reg::R8, Reg::R9];

pub struct Codegen {
    asm: Asm,
    entry: usize,
    /// Where the startup code calls `main`.
    main_call: usize,
    /// Offset of each function defined so far, by id.
    funcs: Vec<Option<usize>>,
    /// Calls to fill in at the end: where the displacement is, and the callee.
    calls: Vec<(usize, FuncId)>,
    /// Set when some jump or call cannot reach its target.
    too_large: bool,

    // State of the function being generated.
    /// Offset of each label, once it is placed.
    labels: Vec<Option<usize>>,
    /// Jumps to fill in at the end of the function.
    jumps: Vec<(usize, Label)>,
    loops: Vec<Loop>,
    /// Number of 8-byte values pushed on the stack and not yet popped.
    pushed: usize,
}

#[derive(Clone, Copy)]
struct Label(u32);

/// Where `break` and `continue` go in the innermost loop.
struct Loop {
    break_to: Label,
    continue_to: Label,
}

impl Codegen {
    pub fn new() -> Self {
        let mut asm = Asm::default();

        // The kernel jumps here. Call main and exit with its return value.
        let entry = asm.code.len();
        asm.xor(Reg::Rbp, Reg::Rbp); // marks the outermost stack frame, as the ABI asks
        let main_call = asm.call();
        asm.mov(Reg::Rdi, Reg::Rax);
        asm.mov_imm(Reg::Rax, SYS_EXIT_GROUP);
        asm.syscall();

        Codegen {
            asm,
            entry,
            main_call,
            funcs: Vec::new(),
            calls: Vec::new(),
            too_large: false,
            labels: Vec::new(),
            jumps: Vec::new(),
            loops: Vec::new(),
            pushed: 0,
        }
    }

    pub fn function(&mut self, func: &Function, ast: &Ast) {
        let index = func.id.0 as usize;
        if self.funcs.len() <= index {
            self.funcs.resize(index + 1, None);
        }
        self.funcs[index] = Some(self.asm.code.len());

        self.asm.push(Reg::Rbp);
        self.asm.mov_rbp_rsp();
        if func.frame_size > 0 {
            self.asm.sub_rsp(func.frame_size);
        }
        // Move the register parameters into their slots, so that they are
        // variables like any other.
        let reg_params = func.params.min(REGISTER_ARGS) as usize;
        for (i, &reg) in ARG_REGS[..reg_params].iter().enumerate() {
            self.asm.store(-((i as Slot + 1) * INT_SIZE as Slot), reg);
        }

        let body = ast.stmt_list(func.body);
        for &stmt in body {
            self.stmt(ast, stmt);
        }
        let ends_with_return = body
            .last()
            .is_some_and(|&last| matches!(ast.stmt(last), Stmt::Return(_)));
        if !ends_with_return {
            // Running off the end of main returns 0 (C11 5.1.2.2.3). For any
            // other function the caller may not use the value.
            if func.is_main {
                self.asm.xor(Reg::Rax, Reg::Rax);
            }
            self.asm.leave();
            self.asm.ret();
        }

        for (at, label) in std::mem::take(&mut self.jumps) {
            let target = self.labels[label.0 as usize].expect("every label is placed");
            self.patch(at, target);
        }
        self.labels.clear();
        debug_assert!(self.loops.is_empty() && self.pushed == 0);
    }

    /// Call after the last function. `main` must have been generated.
    pub fn finish(mut self, main: FuncId) -> Result<Image, Error> {
        self.calls.push((self.main_call, main));
        for (at, func) in std::mem::take(&mut self.calls) {
            let target = self.funcs[func.0 as usize].expect("every called function is defined");
            self.patch(at, target);
        }
        if self.too_large {
            return Err(Error::global(
                "program is too large: more than 2 GiB of code",
            ));
        }
        Ok(Image {
            code: self.asm.code,
            entry: self.entry,
        })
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
        match ast.stmt(id) {
            Stmt::Empty => {}
            Stmt::Expr(value) => self.expr(ast, value),
            Stmt::Return(value) => {
                self.expr(ast, value);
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
                self.loop_body(ast, body, end, top);
                self.jump(top);
                self.place(end);
            }
            Stmt::DoWhile(body, cond) => {
                let top = self.new_label();
                let check = self.new_label();
                let end = self.new_label();
                self.place(top);
                self.loop_body(ast, body, end, check);
                self.place(check);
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
                    self.branch(ast, cond, false, end);
                }
                self.loop_body(ast, body, end, next);
                self.place(next);
                if let Some(step) = step {
                    self.expr(ast, step);
                }
                self.jump(top);
                self.place(end);
            }
            Stmt::Break => {
                let to = self.loops.last().expect("break is inside a loop").break_to;
                self.jump(to);
            }
            Stmt::Continue => {
                let to = self
                    .loops
                    .last()
                    .expect("continue is inside a loop")
                    .continue_to;
                self.jump(to);
            }
        }
    }

    fn loop_body(&mut self, ast: &Ast, body: StmtId, break_to: Label, continue_to: Label) {
        self.loops.push(Loop {
            break_to,
            continue_to,
        });
        self.stmt(ast, body);
        self.loops.pop();
    }

    // Expressions

    /// Computes an expression into `eax`.
    fn expr(&mut self, ast: &Ast, id: ExprId) {
        match ast.expr(id) {
            Expr::Int(_) | Expr::Local(_) => self.load_simple(ast, Reg::Rax, id),
            Expr::Unary(op, operand) => {
                self.expr(ast, operand);
                match op {
                    UnaryOp::Plus => {}
                    UnaryOp::Negate => self.asm.neg(Reg::Rax),
                    UnaryOp::BitNot => self.asm.not(Reg::Rax),
                    UnaryOp::LogicalNot => {
                        self.asm.test(Reg::Rax, Reg::Rax);
                        self.asm.set_eax(Cond::Equal);
                    }
                }
            }
            Expr::Binary(op, left, right) => {
                self.operands(ast, left, right);
                self.binary_op(op);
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
            Expr::Assign(slot, value) => {
                self.expr(ast, value);
                self.asm.store(slot, Reg::Rax);
            }
            Expr::AssignOp(op, slot, value) => {
                if is_simple(ast, value) {
                    self.asm.load(Reg::Rax, slot);
                    self.load_simple(ast, Reg::Rcx, value);
                } else {
                    self.expr(ast, value);
                    self.asm.mov(Reg::Rcx, Reg::Rax);
                    self.asm.load(Reg::Rax, slot);
                }
                self.binary_op(op);
                self.asm.store(slot, Reg::Rax);
            }
            Expr::Increment {
                slot,
                delta,
                postfix,
            } => {
                self.asm.load(Reg::Rax, slot);
                if postfix {
                    // The value is the old one, so the new one is made in ecx.
                    self.asm.mov(Reg::Rcx, Reg::Rax);
                    self.asm.add_imm8(Reg::Rcx, delta);
                    self.asm.store(slot, Reg::Rcx);
                } else {
                    self.asm.add_imm8(Reg::Rax, delta);
                    self.asm.store(slot, Reg::Rax);
                }
            }
            Expr::Call(func, args) => self.call(ast, func, ast.expr_list(args)),
            Expr::Comma(left, right) => {
                self.expr(ast, left);
                self.expr(ast, right);
            }
        }
    }

    /// Computes `left` into `eax` and `right` into `ecx`.
    fn operands(&mut self, ast: &Ast, left: ExprId, right: ExprId) {
        if is_simple(ast, right) {
            self.expr(ast, left);
            self.load_simple(ast, Reg::Rcx, right);
        } else if is_simple(ast, left) {
            self.expr(ast, right);
            self.asm.mov(Reg::Rcx, Reg::Rax);
            self.load_simple(ast, Reg::Rax, left);
        } else {
            self.expr(ast, left);
            self.push_rax();
            self.expr(ast, right);
            self.asm.mov(Reg::Rcx, Reg::Rax);
            self.pop(Reg::Rax);
        }
    }

    /// Loads a constant or a variable into `reg`, touching nothing else.
    fn load_simple(&mut self, ast: &Ast, reg: Reg, id: ExprId) {
        match ast.expr(id) {
            Expr::Int(0) => self.asm.xor(reg, reg),
            Expr::Int(value) => self.asm.mov_imm(reg, value),
            Expr::Local(slot) => self.asm.load(reg, slot),
            _ => unreachable!("not a constant or a variable"),
        }
    }

    /// Applies `op` to `eax` and `ecx`, leaving the result in `eax`.
    fn binary_op(&mut self, op: BinaryOp) {
        let (rax, rcx) = (Reg::Rax, Reg::Rcx);
        match op {
            BinaryOp::Add => self.asm.add(rax, rcx),
            BinaryOp::Sub => self.asm.sub(rax, rcx),
            BinaryOp::Mul => self.asm.imul_eax_ecx(),
            BinaryOp::Div => {
                self.asm.cdq();
                self.asm.idiv(rcx);
            }
            BinaryOp::Rem => {
                self.asm.cdq();
                self.asm.idiv(rcx);
                self.asm.mov(rax, Reg::Rdx);
            }
            BinaryOp::Shl => self.asm.shl_cl(rax),
            // Shifting a negative number right keeps the sign, as gcc does.
            BinaryOp::Shr => self.asm.sar_cl(rax),
            BinaryOp::BitAnd => self.asm.and(rax, rcx),
            BinaryOp::BitOr => self.asm.or(rax, rcx),
            BinaryOp::BitXor => self.asm.xor(rax, rcx),
            BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge => {
                self.asm.cmp(rax, rcx);
                self.asm
                    .set_eax(comparison(op).expect("op is a comparison"));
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
            Expr::Unary(UnaryOp::LogicalNot, operand) => self.branch(ast, operand, !when, target),
            Expr::Binary(op, left, right) if comparison(op).is_some() => {
                let holds = comparison(op).expect("checked by the guard");
                self.operands(ast, left, right);
                self.asm.cmp(Reg::Rax, Reg::Rcx);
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

    fn call(&mut self, ast: &Ast, func: FuncId, args: &[ExprId]) {
        let (in_regs, on_stack) = args.split_at(args.len().min(ARG_REGS.len()));

        // The ABI wants rsp to be a multiple of 16 at the call. It is one
        // when nothing is pushed, so the pushes must come to an even number.
        let padding = (self.pushed + on_stack.len()) % 2;
        if padding == 1 {
            self.asm.sub_rsp(8);
            self.pushed += 1;
        }
        // The first stack argument must end up at the lowest address.
        for &arg in on_stack.iter().rev() {
            self.expr(ast, arg);
            self.push_rax();
        }

        // Computing an argument may use any register, so no argument
        // register is set until all of them have been computed. All but the
        // last wait on the stack.
        let computed = |&(_, &arg): &(usize, &ExprId)| !is_simple(ast, arg);
        let last_computed = in_regs.iter().enumerate().rfind(computed);
        for (i, &arg) in in_regs.iter().enumerate().filter(computed) {
            self.expr(ast, arg);
            if Some(i) == last_computed.map(|(i, _)| i) {
                self.asm.mov(ARG_REGS[i], Reg::Rax);
            } else {
                self.push_rax();
            }
        }
        for (i, _) in in_regs.iter().enumerate().filter(computed).rev() {
            if Some(i) != last_computed.map(|(i, _)| i) {
                self.pop(ARG_REGS[i]);
            }
        }
        for (i, &arg) in in_regs.iter().enumerate() {
            if is_simple(ast, arg) {
                self.load_simple(ast, ARG_REGS[i], arg);
            }
        }

        let at = self.asm.call();
        self.calls.push((at, func));

        let to_drop = on_stack.len() + padding;
        if to_drop > 0 {
            match u32::try_from(to_drop * 8) {
                Ok(bytes) if bytes <= i32::MAX as u32 => self.asm.add_rsp(bytes),
                _ => self.too_large = true,
            }
            self.pushed -= to_drop;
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
    matches!(ast.expr(id), Expr::Int(_) | Expr::Local(_))
}

/// The condition under which `left op right` holds, if `op` is a comparison.
fn comparison(op: BinaryOp) -> Option<Cond> {
    Some(match op {
        BinaryOp::Eq => Cond::Equal,
        BinaryOp::Ne => Cond::NotEqual,
        BinaryOp::Lt => Cond::Less,
        BinaryOp::Le => Cond::LessOrEqual,
        BinaryOp::Gt => Cond::Greater,
        BinaryOp::Ge => Cond::GreaterOrEqual,
        _ => return None,
    })
}

/// A register, by its number in the instruction encoding. Each method of
/// `Asm` says whether it uses the 64-bit register or its low 32 bits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reg {
    Rax = 0,
    Rcx = 1,
    Rdx = 2,
    Rsi = 6,
    Rdi = 7,
    Rbp = 5,
    R8 = 8,
    R9 = 9,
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

/// A condition tested by `jcc` and `setcc` after comparing signed values.
/// The value is the condition's number in the instruction encoding.
#[derive(Clone, Copy)]
enum Cond {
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
            Cond::Equal => Cond::NotEqual,
            Cond::NotEqual => Cond::Equal,
            Cond::Less => Cond::GreaterOrEqual,
            Cond::GreaterOrEqual => Cond::Less,
            Cond::LessOrEqual => Cond::Greater,
            Cond::Greater => Cond::LessOrEqual,
        }
    }
}

/// The instruction encoder. All arithmetic is on 32-bit registers; only the
/// stack instructions use the full 64 bits.
#[derive(Default)]
struct Asm {
    code: Vec<u8>,
}

impl Asm {
    /// Emits `opcode` with two registers as operands: `rm` is the one in the
    /// instruction's register-or-memory field, `reg` the other.
    fn op_reg_reg(&mut self, opcode: u8, rm: Reg, reg: Reg) {
        if rm.is_extended() || reg.is_extended() {
            self.code
                .push(0x40 | (u8::from(reg.is_extended()) << 2) | u8::from(rm.is_extended()));
        }
        self.code
            .extend([opcode, 0xC0 | (reg.low() << 3) | rm.low()]);
    }

    /// Emits `opcode` with a register and the variable in `slot` as operands.
    fn op_reg_slot(&mut self, opcode: u8, reg: Reg, slot: Slot) {
        if reg.is_extended() {
            self.code.push(0x44);
        }
        self.code.push(opcode);
        // The memory operand is [rbp + displacement], with the displacement
        // in one byte when it fits.
        match i8::try_from(slot) {
            Ok(short) => self.code.extend([0x45 | (reg.low() << 3), short as u8]),
            Err(_) => {
                self.code.push(0x85 | (reg.low() << 3));
                self.code.extend(slot.to_le_bytes());
            }
        }
    }

    /// `mov dst, src`
    fn mov(&mut self, dst: Reg, src: Reg) {
        self.op_reg_reg(0x89, dst, src);
    }

    /// `mov reg, value`
    fn mov_imm(&mut self, reg: Reg, value: i32) {
        if reg.is_extended() {
            self.code.push(0x41);
        }
        self.code.push(0xB8 | reg.low());
        self.code.extend(value.to_le_bytes());
    }

    /// `mov reg, [variable]`
    fn load(&mut self, reg: Reg, slot: Slot) {
        self.op_reg_slot(0x8B, reg, slot);
    }

    /// `mov [variable], reg`
    fn store(&mut self, slot: Slot, reg: Reg) {
        self.op_reg_slot(0x89, reg, slot);
    }

    fn add(&mut self, dst: Reg, src: Reg) {
        self.op_reg_reg(0x01, dst, src);
    }

    fn sub(&mut self, dst: Reg, src: Reg) {
        self.op_reg_reg(0x29, dst, src);
    }

    fn and(&mut self, dst: Reg, src: Reg) {
        self.op_reg_reg(0x21, dst, src);
    }

    fn or(&mut self, dst: Reg, src: Reg) {
        self.op_reg_reg(0x09, dst, src);
    }

    fn xor(&mut self, dst: Reg, src: Reg) {
        self.op_reg_reg(0x31, dst, src);
    }

    fn cmp(&mut self, left: Reg, right: Reg) {
        self.op_reg_reg(0x39, left, right);
    }

    fn test(&mut self, left: Reg, right: Reg) {
        self.op_reg_reg(0x85, left, right);
    }

    /// `add reg, value`
    fn add_imm8(&mut self, reg: Reg, value: i8) {
        debug_assert!(!reg.is_extended());
        self.code.extend([0x83, 0xC0 | reg.low(), value as u8]);
    }

    fn imul_eax_ecx(&mut self) {
        self.code.extend([0x0F, 0xAF, 0xC1]);
    }

    /// Sign-extends `eax` into `edx:eax`, the dividend of `idiv`.
    fn cdq(&mut self) {
        self.code.push(0x99);
    }

    /// Divides `edx:eax` by `reg`: quotient to `eax`, remainder to `edx`.
    fn idiv(&mut self, reg: Reg) {
        debug_assert!(!reg.is_extended());
        self.code.extend([0xF7, 0xF8 | reg.low()]);
    }

    fn neg(&mut self, reg: Reg) {
        debug_assert!(!reg.is_extended());
        self.code.extend([0xF7, 0xD8 | reg.low()]);
    }

    fn not(&mut self, reg: Reg) {
        debug_assert!(!reg.is_extended());
        self.code.extend([0xF7, 0xD0 | reg.low()]);
    }

    /// `shl reg, cl`
    fn shl_cl(&mut self, reg: Reg) {
        debug_assert!(!reg.is_extended());
        self.code.extend([0xD3, 0xE0 | reg.low()]);
    }

    /// `sar reg, cl`
    fn sar_cl(&mut self, reg: Reg) {
        debug_assert!(!reg.is_extended());
        self.code.extend([0xD3, 0xF8 | reg.low()]);
    }

    /// Sets `eax` to 1 if `cond` holds and to 0 otherwise: `setcc al`, then
    /// `movzx eax, al`.
    fn set_eax(&mut self, cond: Cond) {
        self.code.extend([0x0F, 0x90 | cond as u8, 0xC0]);
        self.code.extend([0x0F, 0xB6, 0xC0]);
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
        self.code.push(0xE8);
        self.displacement()
    }

    /// Emits a jump, like `call`.
    fn jmp(&mut self) -> usize {
        self.code.push(0xE9);
        self.displacement()
    }

    /// Emits a conditional jump, like `call`.
    fn jcc(&mut self, cond: Cond) -> usize {
        self.code.extend([0x0F, 0x80 | cond as u8]);
        self.displacement()
    }

    fn displacement(&mut self) -> usize {
        let at = self.code.len();
        self.code.extend([0; 4]);
        at
    }
}
