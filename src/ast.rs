//! The syntax tree of one function.
//!
//! Nodes live in flat vectors and refer to each other by index. The same
//! vectors are cleared and reused for every function, so building a tree
//! costs no allocation once they have grown.
//!
//! The parser resolves names and types. The generator only needs storage
//! locations, access widths and the stride of each pointer operation.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExprId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StmtId(u32);

/// Identifies a function for the whole compilation, in order of first
/// declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FuncId(pub u32);

/// Where a variable lives: its offset from the frame pointer, in bytes.
pub type Slot = i32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Width {
    Void,
    Bool,
    Char,
    UChar,
    Short,
    UShort,
    Int,
    UInt,
    Long,
    ULong,
    Float,
    Double,
    LongDouble,
    Pointer,
    Bits(BitField),
    /// Arrays and structs are represented by their address.
    Block(u32),
}

impl Width {
    /// Register representation after extracting a bit-field.
    pub fn scalar(self) -> Self {
        let Self::Bits(field) = self else { return self };
        match (field.bits > 32, field.signed) {
            _ if field.boolean => Self::Bool,
            (false, true) => Self::Int,
            (false, false) => Self::UInt,
            (true, true) => Self::Long,
            (true, false) => Self::ULong,
        }
    }

    pub fn words(self) -> u32 {
        match self {
            Self::Block(n) => n.div_ceil(8),
            Self::LongDouble => 2,
            _ => 1,
        }
    }

    pub fn floating(self) -> bool {
        matches!(self, Self::Float | Self::Double | Self::LongDouble)
    }

    pub fn wide(self) -> bool {
        matches!(
            self,
            Self::Long | Self::ULong | Self::Pointer | Self::Double
        )
    }
}

/// A slice of a naturally aligned storage unit at the member offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BitField {
    pub boolean: bool,
    pub bytes: u8,
    pub shift: u8,
    pub bits: u8,
    pub signed: bool,
}

/// Offset in initialized storage or in the zero-filled region after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DataRef {
    Bytes(u32),
    Zero(u32),
    /// Index of an extern or tentative definition whose storage is undecided.
    Symbol(u32),
    Function(FuncId),
    /// Symbol index of an object with one copy per thread.
    Thread(u32),
    /// A label whose address is taken. Its function resolves the reference.
    Label(u32),
    /// Where such an object is defined, in the initial image of each copy.
    ThreadBytes(u32),
}

#[derive(Default)]
pub struct Thread {
    pub bytes: Vec<u8>,
    pub align: u32,
    pub pointers: Vec<(u32, DataRef, i64)>,
}

#[derive(Default)]
pub struct Data {
    pub bytes: Vec<u8>,
    pub bss: u32,
    pub align: u32,
    /// Pointer initializers: byte offset, target object and byte addend.
    pub pointers: Vec<(u32, DataRef, i64)>,
    pub thread: Thread,
    /// Internal-linkage names in the combined function/object symbol order.
    pub internal: crate::hash::HashSet<usize>,
}

/// SysV classifies each eightbyte of a small record independently.
/// A pair of floats in one eightbyte travels together in one XMM register.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Abi {
    pub width: Width,
    pub classes: [AbiClass; 2],
    pub align16: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AbiClass {
    Empty,
    Integer,
    Sse,
    // Arguments go on the stack, results in st(0).
    X87,
    Memory,
}

impl Abi {
    pub fn memory(self) -> bool {
        self.classes[0] == AbiClass::Memory
    }

    pub fn x87(self) -> bool {
        self.classes[0] == AbiClass::X87
    }

    pub fn register_words(self) -> u32 {
        if self.classes[1] == AbiClass::Empty {
            1
        } else {
            2
        }
    }

    pub fn registers(self) -> Registers {
        let mut used = Registers::default();
        for part in self.parts() {
            used.next(part);
        }
        used
    }

    /// Spill widths in address order. Only used for register values.
    pub fn parts(self) -> impl Iterator<Item = Width> {
        debug_assert!(!self.memory() && !self.x87());
        (0..self.register_words()).map(move |i| match self.width {
            Width::Block(_) if self.classes[i as usize] == AbiClass::Sse => Width::Double,
            Width::Block(_) => Width::ULong,
            scalar => scalar,
        })
    }
}

/// A call or va_arg materialises a record in its own frame slot. In a
/// function definition the slot holds the hidden result pointer, if any.
#[derive(Clone, Copy, Debug, Hash)]
pub struct ResultValue {
    pub abi: Abi,
    pub slot: Slot,
}

#[derive(Clone, Copy, Debug, Hash)]
pub struct Argument {
    pub id: ExprId,
    pub abi: Abi,
    pub register: Option<Registers>,
    pub pad_before: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Registers {
    pub gp: u8,
    pub fp: u8,
}

impl Registers {
    pub fn arguments(result: ResultValue) -> Self {
        Self {
            gp: u8::from(result.abi.memory()),
            fp: 0,
        }
    }

    pub fn next(&mut self, width: Width) -> u8 {
        let used = if width.floating() {
            &mut self.fp
        } else {
            &mut self.gp
        };
        let index = *used;
        *used += 1;
        index
    }

    // SysV assigns the entire argument to the stack if either register
    // bank runs out. Leave both cursors unchanged for later arguments.
    pub fn allocate(&mut self, abi: Abi) -> Option<Self> {
        if abi.memory() || abi.x87() {
            return None;
        }
        let used = abi.registers();
        let end = Self {
            gp: self.gp + used.gp,
            fp: self.fp + used.fp,
        };
        if end.gp > REGISTER_ARGS || end.fp > XMM_ARGS {
            return None;
        }
        Some(std::mem::replace(self, end))
    }
}

/// A run of expressions, such as the arguments of a call.
#[derive(Clone, Copy, Debug, Hash)]
pub struct ExprList {
    start: u32,
    len: u32,
}

/// A run of statements, such as the contents of a block.
#[derive(Clone, Copy, Debug, Hash)]
pub struct StmtList {
    start: u32,
    len: u32,
}

#[derive(Clone, Copy, Debug, Hash)]
pub enum Expr {
    Int(i32),
    /// Raw bits of an integer or floating constant.
    Number(u64, Width),
    Extended(crate::extended::Extended),
    Function(FuncId),
    Local(Slot, Width),
    Global(DataRef, Width),
    /// The address of this thread's copy of an object, by symbol index.
    Thread(u32),
    /// GNU C `&&label`: the label and the number of the reference.
    LabelAddress(u32, u32),
    Deref(ExprId, Width),
    Address(ExprId),
    Alloca(ExprId),
    Cast(ExprId, Width, Width),
    Unary(UnaryOp, ExprId, Width),
    /// The width is the common operand type, not the result of a comparison.
    Binary(BinaryOp, ExprId, ExprId, Width),
    /// `a && b`
    LogicalAnd(ExprId, ExprId),
    /// `a || b`
    LogicalOr(ExprId, ExprId),
    /// `cond ? a : b`
    Conditional(ExprId, ExprId, ExprId),
    /// Targets are addressable expressions, evaluated exactly once.
    Assign(ExprId, ExprId, Width),
    AssignOp(BinaryOp, ExprId, ExprId, Width),
    /// Pointer steps use bytes, or multiples of a saved VLA stride.
    Increment {
        target: ExprId,
        delta: i32,
        stride: Option<Slot>,
        postfix: bool,
    },
    /// Function designator, arguments, result location and variadic flag.
    Call(ExprId, ExprList, ResultValue, bool),
    AtomicLoad(ExprId, Width),
    CompareExchange(ExprId, ExprId, ExprId, Width),
    AtomicUpdate(AtomicOp, ExprId, ExprId, Width),
    /// Stores `new` if the object equals `old`. The result is the previous
    /// value, or whether they were equal.
    CompareSwap {
        address: ExprId,
        old: ExprId,
        new: ExprId,
        width: Width,
        success: bool,
    },
    Fence,
    /// Stores an exact result converted to an integer of the given width
    /// and yields whether that changed its value.
    Overflow {
        op: Arithmetic,
        left: ExprId,
        right: ExprId,
        /// Whether each operand was sign-extended to 64 bits.
        signed: (bool, bool),
        result: ExprId,
        width: Width,
    },
    Trap,
    Pause,
    FrameAddress,
    VaStart(ExprId),
    VaArg(ExprId, ResultValue),
    VaCopy(ExprId, ExprId),
    VaEnd(ExprId),
    Sequence(StmtList, ExprId),
    /// `a, b`
    Comma(ExprId, ExprId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AtomicOp {
    Store {
        seq_cst: bool,
    },
    FetchAdd,
    AddFetch,
    FetchSub,
    SubFetch,
    Exchange,
    /// Yields the stored value, like any assignment.
    Assign,
    /// Yields the new value if `updated` is set and the old one otherwise.
    Bits {
        op: BitOp,
        updated: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BitOp {
    And,
    Or,
    Xor,
    Nand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arithmetic {
    Add,
    Sub,
    Mul,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnaryOp {
    /// `+a`. Does nothing, but its result is not assignable.
    Plus,
    Negate,
    /// `~a`
    BitNot,
    ClzLong,
    ByteSwap,
    /// `!a`
    LogicalNot,
    CtzLong,
    /// One plus the index of the lowest set bit, or zero if there is none.
    FfsLong,
    PopCount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    /// Pointer on the left; scale integer offsets by the element size.
    PtrAdd(u32),
    PtrSub(u32),
    PtrDiff(u32),
    PtrEq,
    PtrNe,
    PtrLt,
    PtrLe,
    PtrGt,
    PtrGe,
}

#[derive(Clone, Copy, Debug, Hash)]
pub enum Stmt {
    Empty,
    Zero(Slot, u32),
    ArraySize {
        count: ExprId,
        stride: ExprId,
        size: Slot,
    },
    Allocate {
        size: Slot,
        address: Slot,
    },
    Restore(Slot),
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
    Switch {
        value: ExprId,
        body: StmtId,
        cases: Option<u32>,
        default: Option<u32>,
    },
    Label(u32, StmtId),
    Goto(u32),
    GotoAddress(ExprId),
    Break,
    Continue,
}

/// Cases can be interleaved with those of a nested switch. Each switch
/// links only its own cases, independently of the shape of the body.
#[derive(Hash)]
pub struct Case {
    pub value: u64,
    /// How many more values follow in a GNU C range, and their width.
    pub span: u64,
    pub wide: bool,
    pub label: u32,
    pub next: Option<u32>,
}

#[derive(Default)]
pub struct Ast {
    exprs: Vec<Expr>,
    stmts: Vec<Stmt>,
    expr_lists: Vec<Argument>,
    stmt_lists: Vec<StmtId>,
    pub cases: Vec<Case>,
    pub label_count: u32,
    pub has_alloca: bool,
    /// Left empty without -g.
    pub positions: Positions,
    /// Labels whose address is taken, by the number of the reference.
    pub label_references: Vec<(u32, u32)>,
}

/// Where the statements of a function are in the source, for line tables.
#[derive(Default)]
pub struct Positions {
    /// The function's name and the brace that ends its body.
    pub function: Option<(u32, u32)>,
    stmts: Vec<Option<u32>>,
    // Conditions and steps of loops, in the order of their expressions.
    exprs: Vec<(u32, u32)>,
}

impl Positions {
    pub fn set_stmt(&mut self, id: StmtId, pos: Option<u32>) {
        let index = id.0 as usize;
        if self.stmts.len() <= index {
            self.stmts.resize(index + 1, None);
        }
        self.stmts[index] = pos;
    }

    pub fn stmt(&self, id: StmtId) -> Option<u32> {
        self.stmts.get(id.0 as usize).copied().flatten()
    }

    pub fn set_expr(&mut self, id: ExprId, pos: u32) {
        self.exprs.push((id.0, pos));
    }

    pub fn expr(&self, id: ExprId) -> Option<u32> {
        let index = self.exprs.binary_search_by_key(&id.0, |e| e.0).ok()?;
        Some(self.exprs[index].1)
    }

    fn clear(&mut self) {
        self.function = None;
        self.stmts.clear();
        self.exprs.clear();
    }
}

impl Ast {
    /// Hash the inputs to code generation. Only relocation targets are
    /// omitted. Their expression indices let us bind them again on reuse.
    pub fn code_key(&self, func: &Function, key: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        let Function {
            id: _,
            name: _,
            params,
            result,
            va_save,
            stack_args,
            frame_size,
            body,
        } = func;
        (params, result, va_save, stack_args, frame_size, body).hash(key);
        let Self {
            exprs,
            stmts,
            expr_lists,
            stmt_lists,
            cases,
            label_count,
            has_alloca: _,       // Alloca nodes already participate in the key.
            label_references: _, // So do the expressions they come from.
            positions: _,        // The function cache is not used with -g.
        } = self;
        exprs.len().hash(key);
        for &expr in exprs {
            match expr {
                Expr::Function(_) => Expr::Function(FuncId(0)),
                Expr::Global(_, width) => Expr::Global(DataRef::Bytes(0), width),
                Expr::Thread(_) => Expr::Thread(0),
                Expr::LabelAddress(label, _) => Expr::LabelAddress(label, 0),
                other => other,
            }
            .hash(key);
        }
        (stmts, expr_lists, stmt_lists, cases, label_count).hash(key);
    }

    pub fn relocation(&self, index: u32) -> Option<DataRef> {
        match *self.exprs.get(index as usize)? {
            Expr::Function(id) => Some(DataRef::Function(id)),
            Expr::Global(data, _) => Some(data),
            Expr::Thread(symbol) => Some(DataRef::Thread(symbol)),
            _ => None,
        }
    }

    /// Forgets every node but keeps the memory.
    pub fn clear(&mut self) {
        self.exprs.clear();
        self.stmts.clear();
        self.expr_lists.clear();
        self.stmt_lists.clear();
        self.cases.clear();
        self.label_count = 0;
        self.label_references.clear();
        self.has_alloca = false;
        self.positions.clear();
    }

    pub fn new_label(&mut self) -> u32 {
        let id = self.label_count;
        self.label_count += 1;
        id
    }

    pub fn add_expr(&mut self, expr: Expr) -> ExprId {
        self.exprs.push(expr);
        ExprId(self.exprs.len() as u32 - 1)
    }

    pub fn add_stmt(&mut self, stmt: Stmt) -> StmtId {
        self.stmts.push(stmt);
        StmtId(self.stmts.len() as u32 - 1)
    }

    pub fn add_expr_list(&mut self, items: &[Argument]) -> ExprList {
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

    pub fn exprs_mut(&mut self) -> &mut [Expr] {
        &mut self.exprs
    }

    pub fn expr(&self, id: ExprId) -> Expr {
        self.exprs[id.0 as usize]
    }

    pub fn replace_stmt(&mut self, id: StmtId, stmt: Stmt) {
        self.stmts[id.0 as usize] = stmt;
    }

    pub fn stmt(&self, id: StmtId) -> Stmt {
        self.stmts[id.0 as usize]
    }

    pub fn expr_list(&self, list: ExprList) -> &[Argument] {
        &self.expr_lists[list.start as usize..][..list.len as usize]
    }

    pub fn stmt_list(&self, list: StmtList) -> &[StmtId] {
        &self.stmt_lists[list.start as usize..][..list.len as usize]
    }
}

/// Sizes of the independent SysV argument register banks.
pub const REGISTER_ARGS: u8 = 6;
pub const XMM_ARGS: u8 = 8;

/// A function definition, ready for code generation. Its nodes are in the
/// `Ast` that was passed to the parser along with it.
///
/// Only register parameters need spilling. Stack parameters stay in the
/// caller's frame, from offset 16 upwards in steps of 8.
pub struct Function<'a> {
    pub id: FuncId,
    pub name: &'a str,
    pub params: Vec<(Slot, Width)>,
    pub result: ResultValue,
    /// Base of the SysV register-save area in a variadic function.
    pub va_save: Option<Slot>,
    /// Bytes occupied by named stack arguments.
    pub stack_args: u32,
    /// Bytes of stack to reserve for variables: a multiple of 16.
    pub frame_size: u32,
    pub body: StmtList,
}
