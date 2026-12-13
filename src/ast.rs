//! The syntax tree of one function.
//!
//! Nodes live in flat vectors and refer to each other by index. The same
//! vectors are cleared and reused for every function, so building a tree
//! costs no allocation once they have grown.
//!
//! Names are gone by the time a node is built: the parser has already turned
//! each variable into its place in the stack frame and each called function
//! into its id.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExprId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StmtId(u32);

/// Identifies a function for the whole compilation, in order of first
/// declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FuncId(pub u32);

/// Where a variable lives: its offset from the frame pointer, in bytes.
pub type Slot = i32;

/// A run of expressions, such as the arguments of a call.
#[derive(Clone, Copy, Debug)]
pub struct ExprList {
    start: u32,
    len: u32,
}

/// A run of statements, such as the contents of a block.
#[derive(Clone, Copy, Debug)]
pub struct StmtList {
    start: u32,
    len: u32,
}

#[derive(Clone, Copy, Debug)]
pub enum Expr {
    Int(i32),
    Local(Slot),
    Unary(UnaryOp, ExprId),
    Binary(BinaryOp, ExprId, ExprId),
    /// `a && b`
    LogicalAnd(ExprId, ExprId),
    /// `a || b`
    LogicalOr(ExprId, ExprId),
    /// `cond ? a : b`
    Conditional(ExprId, ExprId, ExprId),
    /// `variable = value`
    Assign(Slot, ExprId),
    /// `variable op= value`
    AssignOp(BinaryOp, Slot, ExprId),
    /// `++x`, `--x`, `x++` or `x--`. `delta` is 1 or -1. The value is the
    /// old one for the postfix forms and the new one for the prefix forms.
    Increment {
        slot: Slot,
        delta: i8,
        postfix: bool,
    },
    Call(FuncId, ExprList),
    /// `a, b`
    Comma(ExprId, ExprId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    /// `+a`. Does nothing, but its result is not assignable.
    Plus,
    Negate,
    /// `~a`
    BitNot,
    /// `!a`
    LogicalNot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    BitAnd,
    BitOr,
    BitXor,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Copy, Debug)]
pub enum Stmt {
    Empty,
    Expr(ExprId),
    Return(ExprId),
    Block(StmtList),
    If(ExprId, StmtId, Option<StmtId>),
    While(ExprId, StmtId),
    DoWhile(StmtId, ExprId),
    For {
        init: Option<StmtId>,
        cond: Option<ExprId>,
        step: Option<ExprId>,
        body: StmtId,
    },
    Break,
    Continue,
}

#[derive(Default)]
pub struct Ast {
    exprs: Vec<Expr>,
    stmts: Vec<Stmt>,
    expr_lists: Vec<ExprId>,
    stmt_lists: Vec<StmtId>,
}

impl Ast {
    /// Forgets every node but keeps the memory.
    pub fn clear(&mut self) {
        self.exprs.clear();
        self.stmts.clear();
        self.expr_lists.clear();
        self.stmt_lists.clear();
    }

    pub fn add_expr(&mut self, expr: Expr) -> ExprId {
        self.exprs.push(expr);
        ExprId(self.exprs.len() as u32 - 1)
    }

    pub fn add_stmt(&mut self, stmt: Stmt) -> StmtId {
        self.stmts.push(stmt);
        StmtId(self.stmts.len() as u32 - 1)
    }

    pub fn add_expr_list(&mut self, items: &[ExprId]) -> ExprList {
        let start = self.expr_lists.len() as u32;
        self.expr_lists.extend_from_slice(items);
        ExprList {
            start,
            len: items.len() as u32,
        }
    }

    pub fn add_stmt_list(&mut self, items: &[StmtId]) -> StmtList {
        let start = self.stmt_lists.len() as u32;
        self.stmt_lists.extend_from_slice(items);
        StmtList {
            start,
            len: items.len() as u32,
        }
    }

    pub fn expr(&self, id: ExprId) -> Expr {
        self.exprs[id.0 as usize]
    }

    pub fn stmt(&self, id: StmtId) -> Stmt {
        self.stmts[id.0 as usize]
    }

    pub fn expr_list(&self, list: ExprList) -> &[ExprId] {
        &self.expr_lists[list.start as usize..][..list.len as usize]
    }

    pub fn stmt_list(&self, list: StmtList) -> &[StmtId] {
        &self.stmt_lists[list.start as usize..][..list.len as usize]
    }
}

/// Number of arguments passed in registers. Any further ones are passed on
/// the stack.
pub const REGISTER_ARGS: u32 = 6;

/// Size of one `int` variable in the stack frame, in bytes.
pub const INT_SIZE: u32 = 4;

/// A function definition, ready for code generation. Its nodes are in the
/// `Ast` that was passed to the parser along with it.
///
/// The frame is laid out by the parser. Parameters passed in registers get
/// the first slots below the frame pointer, in order: -4, -8 and so on.
/// Parameters passed on the stack stay where the caller put them, from
/// offset 16 upwards in steps of 8.
pub struct Function {
    pub id: FuncId,
    pub is_main: bool,
    pub params: u32,
    /// Bytes of stack to reserve for variables: a multiple of 16.
    pub frame_size: u32,
    pub body: StmtList,
}
