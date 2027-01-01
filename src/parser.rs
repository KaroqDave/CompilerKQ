//! Recursive-descent parser. Names and object types are resolved as each
//! function is parsed. Only type layouts, declarations and static data
//! survive between functions.

mod atomics;
mod builtins;
mod constants;
mod declarations;
mod explain;
mod expressions;
mod flow;
mod format;
mod initializers;
mod intrinsics;
mod lints;
mod numbers;
mod specifiers;
mod threads;
mod vla;

pub use declarations::{Definition, HeaderTypes};

use crate::hash::{HashMap, HashSet};

use crate::ast::{
    Argument, Ast, BinaryOp, BitField, Data, DataRef, Expr, ExprId, FuncId, Function, Registers,
    ResultValue, Slot, Stmt, StmtId, StmtList, UnaryOp, Width,
};
use crate::diag::{Error, Question};
use crate::lexer::{Lexer, Token, TokenKind, decode_literal, decode_wide};
use crate::types::{Field, Kind, Quals, Ty, Types};

/// How deep expressions and statements may nest, counting each operator in a
/// chain such as `a + b + c` as one level. Parsing and code generation
/// recurse once per level, so this bounds the stack they use.
pub const MAX_DEPTH: u32 = 10_000;

/// Largest stack frame a function may have, in bytes.
const MAX_FRAME: u32 = 1 << 30;

pub struct Parser<'a, 'input> {
    lexer: Lexer<'a, 'input>,
    /// The token being looked at; not consumed yet.
    tok: Token,
    /// Keep the positions of statements.
    pub debug: bool,

    funcs: Vec<FuncInfo<'a>>,
    func_ids: HashMap<&'a str, FuncId>,
    redirects: Vec<(FuncId, &'a str)>,
    globals: HashMap<&'a str, (Ty, DataRef)>,
    alignments: HashMap<&'a str, u32>,
    // Retain linkage across scopes even when a name has no file-scope binding.
    block_only: HashSet<&'a str>,
    symbols: Vec<ObjectSymbol<'a>>,
    inline_bodies: Vec<(Function<'a>, Ast)>,
    tags: Vec<(&'a str, Ty)>,
    defining: Vec<Ty>,
    types: Types<'a>,
    data: Data,
    effects: Option<declarations::Effects>,
    function_name: Option<(&'a str, Option<DataRef>)>,
    return_ty: Ty,
    hosted_main: bool,
    unevaluated: bool,
    in_stmt_expr: bool,
    deferred_calls: Vec<FuncId>,
    enum_specifier: bool,
    // Entries of `tags` for enums that are not defined yet.
    forward_enums: Vec<usize>,
    // Where the last specifiers named such an enum.
    undefined_enum: Option<u32>,
    // An enum has the type of its values, so remember apart from that which
    // one the last specifiers named. Only variables of an enum have entries.
    origin: specifiers::Origin,
    enum_locals: Vec<(usize, specifiers::Origin)>,
    enum_globals: HashMap<&'a str, specifiers::Origin>,
    // The names of all members that were written with an enum.
    enum_members: HashSet<&'a str>,
    // How many parameters were written with an enum.
    enum_parameters: u32,
    variadic: bool,
    last_param: Option<&'a str>,
    internal: HashSet<&'a str>,
    names: specifiers::Names<'a>,
    /// Only while a warning is enabled.
    lints: Option<Box<lints::Lints<'a>>>,

    // State of the function being parsed.
    /// Variables in scope, innermost last.
    locals: Vec<Local<'a>>,
    scopes: Vec<Scope>,
    /// Bytes of the frame taken by the variables in scope.
    frame_used: u32,
    /// The most `frame_used` has been in this function.
    frame_max: u32,
    /// Number of loops around the current statement.
    loop_depth: u32,
    vlas: vla::Vlas<'a>,
    switch: Option<Switch>,
    /// Each switch is identified by the source position of its keyword.
    case_values: crate::hash::HashSet<(u32, u64)>,
    labels: HashMap<&'a str, NamedLabel>,
    // A forward goto can allocate a label ID before its definition.
    label_definitions: usize,
    // Numbers references to labels across the whole translation unit.
    label_references: u32,
    /// Current nesting, checked against `MAX_DEPTH`.
    depth: u32,

    // Lists under construction, shared by all nesting levels.
    declarators: declarations::Declarators,
    pending_exprs: Vec<Argument>,
    pending_stmts: Vec<StmtId>,
}

struct Switch {
    vla: usize,
    pos: u32,
    width: Width,
    cases: Option<u32>,
    ranges: bool,
    default: Option<u32>,
}

struct NamedLabel {
    vla: usize,
    id: u32,
    pos: u32,
    defined: bool,
    used: bool,
}

// Left-associative operators wrap trees after parsing their operands. Keep
// the height only while building the tree; code generation needs just the id.
#[derive(Clone, Copy)]
struct ParsedExpr {
    id: ExprId,
    /// Without qualifiers of its own. Those of an object are in `form`.
    ty: Ty,
    height: u16,
    form: Form,
    bitfield: Option<BitField>,
}

// Every operand returns through several levels of the expression parser.
// At this size the results stay in registers.
const _: () = assert!(size_of::<Result<ParsedExpr, Error>>() == 16);
const _: () = assert!(MAX_DEPTH < u16::MAX as u32 / 2);

/// What an expression can be used for, and above that the qualifiers of
/// the object or member that it names.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Form(u8);

impl Form {
    const VALUE: Self = Self(0);
    const PLACE: Self = Self(1);
    /// An integer constant zero cast to `void *`.
    const NULL_CAST: Self = Self(2);
    /// A string literal is also a place.
    const STRING: Self = Self(3);

    fn with(self, quals: Quals) -> Self {
        Self(self.0 | quals.0 << 2)
    }

    fn quals(self) -> Quals {
        Quals(self.0 >> 2)
    }

    fn place(self) -> bool {
        self.0 & 1 != 0
    }
}

struct FuncInfo<'a> {
    name: &'a str,
    ty: Ty,
    defined: bool,
    called: bool,
    inline: bool,
    inline_only: bool,
}

struct ObjectSymbol<'a> {
    name: &'a str,
    tentative: Option<u32>,
    /// Offset and size, once a thread-local object is defined.
    thread: Option<(u32, u32)>,
    /// A static object in a function, which has no entry in `globals`.
    local: bool,
}

struct Local<'a> {
    name: &'a str,
    /// Most names in scope differ in it, and comparing it is cheaper.
    hash: u64,
    slot: Slot,
    data: Option<DataRef>,
    ty: Ty,
}

/// What to restore when a scope ends.
struct Scope {
    vla: usize,
    locals_len: usize,
    tags_len: usize,
    names_len: usize,
    frame_used: u32,
}

pub enum TranslationUnit<'a> {
    Direct(FuncId, Data, Vec<DataRef>),
    Object {
        names: Vec<&'a str>,
        globals: Vec<(&'a str, DataRef, u32)>,
        data: Data,
    },
}

impl<'a, 'input> Parser<'a, 'input> {
    pub fn new(mut lexer: Lexer<'a, 'input>) -> Result<Self, Error> {
        let lints = lexer.checks().then(Box::default);
        let tok = lexer.next_token()?;
        let mut parser = Self::with_types(lexer, tok, Types::new());
        parser.lints = lints;
        Ok(parser)
    }

    fn with_types(lexer: Lexer<'a, 'input>, tok: Token, types: Types<'a>) -> Self {
        Parser {
            lexer,
            tok,
            debug: false,
            funcs: Vec::new(),
            func_ids: HashMap::default(),
            redirects: Vec::new(),
            globals: HashMap::default(),
            alignments: HashMap::default(),
            block_only: HashSet::default(),
            symbols: Vec::new(),
            inline_bodies: Vec::new(),
            tags: Vec::new(),
            defining: Vec::new(),
            types,
            data: Data::default(),
            effects: None,
            function_name: None,
            return_ty: Ty::INT,
            hosted_main: false,
            unevaluated: false,
            in_stmt_expr: false,
            deferred_calls: Vec::new(),
            enum_specifier: false,
            forward_enums: Vec::new(),
            undefined_enum: None,
            origin: specifiers::Origin::Plain,
            enum_locals: Vec::new(),
            enum_globals: HashMap::default(),
            enum_members: HashSet::default(),
            enum_parameters: 0,
            variadic: false,
            last_param: None,
            internal: HashSet::default(),
            names: specifiers::Names::default(),
            lints: None,
            locals: Vec::new(),
            scopes: Vec::new(),
            frame_used: 0,
            frame_max: 0,
            loop_depth: 0,
            vlas: vla::Vlas::default(),
            switch: None,
            case_values: Default::default(),
            labels: HashMap::default(),
            label_definitions: 0,
            label_references: 0,
            depth: 0,
            declarators: Default::default(),
            pending_exprs: Vec::new(),
            pending_stmts: Vec::new(),
        }
    }

    pub fn symbol_name(&self, target: DataRef) -> &str {
        match target {
            DataRef::Function(id) => self.funcs[id.0 as usize].name,
            DataRef::Symbol(n) | DataRef::Thread(n) => self.symbols[n as usize].name,
            _ => unreachable!(),
        }
    }

    pub fn lines(&self, input: &str, rows: &[(usize, u32)]) -> crate::dwarf::Lines {
        self.lexer.lines(input, rows)
    }

    pub fn data(&self) -> &Data {
        &self.data
    }

    /// The `static inline` functions. Only this file can refer to them.
    pub fn internal_inline(&self) -> Vec<FuncId> {
        let functions = self.funcs.iter().enumerate();
        functions
            .filter(|(_, f)| f.inline && f.defined && self.internal.contains(f.name))
            .map(|(i, _)| FuncId(i as u32))
            .collect()
    }

    pub fn finish(mut self, object: bool) -> Result<TranslationUnit<'a>, Error> {
        self.finish_tentatives()?;
        self.lint_file();
        let main = self
            .func_ids
            .get("main")
            .copied()
            .filter(|id| self.funcs[id.0 as usize].defined);
        if !object && main.is_none() {
            return Err(Error::global("no 'main' function defined"));
        }
        for &name in &self.internal {
            if let Some(id) = self.func_ids.get(name) {
                let info = &self.funcs[id.0 as usize];
                if info.called && !info.defined {
                    return Err(Error::global(format!(
                        "static function '{name}' is not defined"
                    )));
                }
            }
        }
        // Only the linker writes the sections that hold line information.
        let link = self.debug
            || self.hosted_main
            || self.symbols.iter().any(|s| {
                // Only the loader of a linked program sets up threads.
                s.local
                    || matches!(
                        self.globals[s.name].1,
                        DataRef::Symbol(_) | DataRef::Thread(_)
                    )
            })
            || self.funcs.iter().any(|f| f.called && !f.defined);
        if !link && !object {
            return Ok(TranslationUnit::Direct(
                main.expect("checked above"),
                self.data,
                self.symbols
                    .iter()
                    .map(|s| self.globals[s.name].1)
                    .collect(),
            ));
        }
        let mut names = vec![""; self.funcs.len()];
        for (name, id) in self.func_ids {
            names[id.0 as usize] = name;
        }
        let mut objects = self.globals;
        let mut globals = Vec::with_capacity(objects.len());
        // Earlier uses of an object still refer to its original symbol index
        // even if this translation unit supplied a definition later on.
        for symbol in self.symbols {
            let name = symbol.name;
            if symbol.local {
                self.data.internal.insert(names.len() + globals.len());
            }
            let declared = (!symbol.local).then(|| objects.remove(name).expect("declared object"));
            globals.push(match (symbol.thread, declared) {
                (Some((offset, size)), _) => (name, DataRef::ThreadBytes(offset), size),
                (None, Some((ty, data))) => (name, data, self.types[ty].size),
                (None, None) => unreachable!("storage of a static object"),
            });
        }
        let start = globals.len();
        globals.extend(
            objects
                .into_iter()
                .map(|(name, (ty, data))| (name, data, self.types[ty].size)),
        );
        globals[start..].sort_unstable_by_key(|g| g.0);
        if !self.internal.is_empty() {
            for (i, name) in names
                .iter()
                .copied()
                .chain(globals.iter().map(|g| g.0))
                .enumerate()
            {
                if self.internal.contains(name) {
                    self.data.internal.insert(i);
                }
            }
        }
        // Resolve linkage by C name before applying system header redirects.
        for (id, symbol) in self.redirects {
            names[id.0 as usize] = symbol;
        }
        Ok(TranslationUnit::Object {
            names,
            globals,
            data: self.data,
        })
    }

    // Scopes and variables

    fn push_scope(&mut self) {
        self.scopes.push(Scope {
            vla: self.vlas.active,
            locals_len: self.locals.len(),
            tags_len: self.tags.len(),
            names_len: self.names.len(),
            frame_used: self.frame_used,
        });
    }

    fn truncate_tags(&mut self, len: usize) {
        self.tags.truncate(len);
        // Later entries follow earlier ones, so stop at the first kept.
        while self.forward_enums.last().is_some_and(|&i| i >= len) {
            self.forward_enums.pop();
        }
    }

    /// Ends the innermost scope. Its variables' slots become free for the
    /// scopes that follow.
    fn pop_scope(&mut self) {
        let scope = self.scopes.pop().expect("a scope is open");
        if self.lints.is_some() {
            self.lint_scope(scope.locals_len);
        }
        self.locals.truncate(scope.locals_len);
        while matches!(self.enum_locals.last(), Some(e) if e.0 >= scope.locals_len) {
            self.enum_locals.pop();
        }
        self.truncate_tags(scope.tags_len);
        self.names.truncate(scope.names_len);
        self.frame_used = scope.frame_used;
        self.vlas.active = scope.vla;
    }

    fn new_slot(&mut self, ty: Ty, pos: u32) -> Result<Slot, Error> {
        let layout = self.types[ty];
        let size = layout.complete_size(pos)?;
        self.reserve(size, layout.object_align(), pos)
    }

    fn result_value(&mut self, ty: Ty, pos: u32) -> Result<ResultValue, Error> {
        let abi = self.types.abi(ty, pos)?;
        let slot = if let Width::Block(size) = abi.width {
            // Reserve whole words so that the last register can be stored
            // without overwriting an adjacent local.
            self.reserve(size.next_multiple_of(8), self.types[ty].align.max(8), pos)?
        } else {
            0
        };
        Ok(ResultValue { abi, slot })
    }

    fn reserve(&mut self, size: u32, align: u32, pos: u32) -> Result<Slot, Error> {
        if align > 16 {
            return Err(Error::at(pos, "stack alignment above 16 is not supported"));
        }
        self.frame_used = (self.frame_used + size).next_multiple_of(align);
        if self.frame_used > MAX_FRAME {
            return Err(Error::at(pos, "function stack frame is too large"));
        }
        self.frame_max = self.frame_max.max(self.frame_used);
        Ok(-(self.frame_used as Slot))
    }

    fn add_local(&mut self, name_tok: Token, slot: Slot, ty: Ty) -> Result<(), Error> {
        self.add_name(name_tok, slot, ty, false)
    }

    fn add_name(
        &mut self,
        name_tok: Token,
        slot: Slot,
        ty: Ty,
        parameter: bool,
    ) -> Result<(), Error> {
        let name = self.text(name_tok);
        let scope_start = self.scopes.last().expect("a scope is open").locals_len;
        if self.locals[scope_start..].iter().any(|l| l.name == name)
            || self.local_type_or_enum(name)
        {
            return Err(
                Error::at(name_tok.start, format!("redefinition of '{name}'")).previous(name),
            );
        }
        if self.origin != specifiers::Origin::Plain {
            self.enum_locals.push((self.locals.len(), self.origin));
        }
        self.locals.push(Local {
            name,
            hash: crate::hash::bytes(name.as_bytes()),
            slot,
            ty,
            data: None,
        });
        if let Some(lints) = &mut self.lints {
            lints.declare(name_tok.start, parameter);
        }
        Ok(())
    }

    fn local(&self, name: &[u8]) -> Option<&Local<'a>> {
        let hash = crate::hash::bytes(name);
        let same = |local: &&Local| local.hash == hash && local.name.as_bytes() == name;
        self.locals.iter().rev().find(same)
    }

    fn add_static(&mut self, token: Token, data: DataRef, ty: Ty) -> Result<(), Error> {
        self.add_local(token, 0, ty)?;
        self.locals.last_mut().unwrap().data = Some(data);
        Ok(())
    }

    fn peek_kind(&mut self) -> Result<TokenKind, Error> {
        Ok(self.lexer.peek()?.kind)
    }

    // Statements

    fn begin_labels(&mut self) {
        self.labels.clear();
        self.vlas.clear();
        self.label_definitions = 0;
        self.case_values.clear();
    }

    fn finish_labels(&self, ast: &mut Ast) -> Result<(), Error> {
        if let Some((name, label)) = self
            .labels
            .iter()
            .filter(|(_, label)| !label.defined)
            .min_by_key(|(_, label)| label.pos)
        {
            return Err(Error::at(label.pos, format!("undefined label '{name}'")));
        }
        self.resolve_vla_jumps(ast)
    }

    /// GNU C `&&label`, including for a label further on.
    fn label_address(&mut self, ast: &mut Ast) -> Result<Expr, Error> {
        let pos = self.bump()?.start;
        let name = self.expect(TokenKind::Ident, "a label name")?;
        if self.scopes.is_empty() {
            return Err(Error::at(pos, "a label address requires a function"));
        }
        let label = self.named_label(ast, name, false)?;
        let known = ast.label_references.iter().find(|r| r.1 == label);
        let number = known.map_or(self.label_references, |r| r.0);
        if known.is_none() {
            self.label_references += 1;
            ast.label_references.push((number, label));
        }
        Ok(Expr::LabelAddress(label, number))
    }

    fn computed_goto(&mut self, ast: &mut Ast) -> Result<Stmt, Error> {
        let start = self.bump()?.start;
        let target = self.expr(ast)?;
        self.expect(TokenKind::Semi, "';'")?;
        let pointer = self.types.pointer(Ty::VOID);
        let target = self.convert(ast, pointer, target, start)?;
        self.vlas.computed.get_or_insert(start);
        Ok(Stmt::GotoAddress(target.id))
    }

    fn named_label(&mut self, ast: &mut Ast, tok: Token, define: bool) -> Result<u32, Error> {
        let name = self.text(tok);
        let hinted = define && self.label_hint();
        let label = self.labels.entry(name).or_insert_with(|| NamedLabel {
            id: ast.new_label(),
            vla: 0,
            pos: tok.start,
            defined: false,
            used: false,
        });
        label.used |= !define || hinted;
        if define {
            if label.defined {
                return Err(
                    Error::at(tok.start, format!("duplicate label '{name}'")).previous(name)
                );
            }
            label.defined = true;
            label.vla = self.vlas.active;
            self.label_definitions += 1;
        }
        Ok(label.id)
    }

    fn switch_stmt(&mut self, ast: &mut Ast) -> Result<Stmt, Error> {
        let pos = self.bump()?.start;
        self.expect(TokenKind::LParen, "'('")?;
        let start = self.tok.start;
        let mut value = self.finish_paren_expr(ast)?;
        value.ty = self.types.plain(value.ty);
        if !value.ty.integer() {
            return Err(Error::at(
                start,
                "'switch' expression must have integer type",
            ));
        }
        let ty = value.promoted();
        let width = value
            .extended_field()
            .map_or(self.types[ty].width(), Width::Bits);
        let value = self.convert(ast, ty, value, start)?;
        let outer = self.switch.replace(Switch {
            vla: self.vlas.active,
            pos,
            width,
            cases: None,
            ranges: false,
            default: None,
        });
        let outer_break = self.vlas.break_to;
        self.vlas.break_to = self.vlas.active;
        let body = self.substatement(ast)?;
        self.vlas.break_to = outer_break;
        let switch = std::mem::replace(&mut self.switch, outer).expect("inside a switch");
        Ok(Stmt::Switch {
            value: value.id,
            body,
            cases: switch.cases,
            default: switch.default,
        })
    }

    fn case_stmt(&mut self, ast: &mut Ast) -> Result<Stmt, Error> {
        let tok = self.bump()?;
        let Some(switch) = &mut self.switch else {
            return Err(Error::at(
                tok.start,
                format!("'{}' outside of a switch", self.text(tok)),
            ));
        };
        if switch.vla != self.vlas.active {
            return Err(Error::at(
                tok.start,
                "switch jumps into the scope of a variable length array",
            ));
        }
        let label = ast.new_label();
        self.label_definitions += 1;
        if tok.kind == TokenKind::KwDefault {
            if switch.default.replace(label).is_some() {
                return Err(Error::at(tok.start, "duplicate 'default' label"));
            }
        } else {
            let start = self.tok.start;
            let value = self.case_value(ast)?;
            let last = if self.eat(TokenKind::Ellipsis)? {
                Some(self.case_value(ast)?)
            } else {
                None
            };
            let switch = self.switch.as_mut().expect("inside a switch");
            // The converted case value must match the register representation
            // of the promoted controlling expression, including for negatives.
            let narrow = |n| constants::narrow(n, switch.width).expect("integer switch type");
            let value = narrow(value);
            let span = last.map_or(0, |last| narrow(last) - value);
            let Ok(span) = u64::try_from(span) else {
                return Err(Error::at(start, "empty case range"));
            };
            let wide = switch.width.scalar().wide();
            let bits = |n| if wide { n as u64 } else { n as u32 as u64 };
            let value = bits(value);
            let mut duplicate = !self.case_values.insert((switch.pos, value));
            switch.ranges |= span != 0;
            if switch.ranges {
                // Two ranges overlap if one contains the start of the other.
                let distance = |from: u64, to: u64| bits(i128::from(to.wrapping_sub(from)));
                let mut next = switch.cases;
                while let Some(case) = next.map(|i| &ast.cases[i as usize]) {
                    duplicate |= distance(case.value, value) <= case.span
                        || distance(value, case.value) <= span;
                    next = case.next;
                }
            }
            if duplicate {
                return Err(Error::at(start, "duplicate case value"));
            }
            ast.cases.push(crate::ast::Case {
                value,
                span,
                wide,
                label,
                next: switch.cases,
            });
            switch.cases = Some(ast.cases.len() as u32 - 1);
        }
        self.expect(TokenKind::Colon, "':'")?;
        Ok(Stmt::Label(label, self.stmt(ast)?))
    }

    fn case_value(&mut self, ast: &mut Ast) -> Result<i128, Error> {
        let start = self.tok.start;
        let expr = self.assignment(ast)?;
        constants::integer(ast, expr.id)
            .filter(|_| expr.ty.integer())
            .ok_or_else(|| {
                Error::at(
                    start,
                    "expected an integer constant expression after 'case'",
                )
            })
    }

    /// Leave the closing brace current so the cache can capture exactly
    /// the body before we read the first token of the next declaration.
    fn block_items(&mut self, ast: &mut Ast) -> Result<StmtList, Error> {
        let base = self.pending_stmts.len();
        let mut returned = false;
        while self.tok.kind != TokenKind::RBrace {
            let labels = self.label_definitions;
            let kind = self.tok.kind;
            let item = match kind {
                TokenKind::Eof => return Err(self.unexpected("'}'")),
                TokenKind::KwStaticAssert => {
                    self.static_assert(ast)?;
                    continue;
                }
                TokenKind::KwRegister | TokenKind::KwAuto => {
                    self.bump()?;
                    self.declaration(ast)?
                }
                TokenKind::KwExtension => {
                    self.bump()?;
                    continue;
                }
                // A label can have the same spelling as a typedef name.
                _ if self.starts_type()
                    && !(self.tok.kind == TokenKind::Ident
                        && self.peek_kind()? == TokenKind::Colon) =>
                {
                    self.declaration(ast)?
                }
                _ => self.stmt(ast)?,
            };
            // Width dispatchers in headers can end in a call to a missing
            // symbol. Parse the fallback for diagnostics, but don't emit a
            // reference after a guaranteed return. A label (including a
            // switch case) can make a later statement reachable again.
            if returned && labels == self.label_definitions {
                continue;
            }
            returned = matches!(ast.stmt(item), Stmt::Return(_));
            self.pending_stmts.push(item);
        }
        let list = ast.add_stmt_list(&self.pending_stmts[base..]);
        self.pending_stmts.truncate(base);
        Ok(list)
    }

    // Each controlled statement also has its own block scope, even
    // without braces (C11 6.8.4 and 6.8.5).
    fn substatement(&mut self, ast: &mut Ast) -> Result<StmtId, Error> {
        self.push_scope();
        let body = self.stmt(ast)?;
        self.pop_scope();
        Ok(body)
    }

    fn else_body(&mut self, ast: &mut Ast) -> Result<StmtId, Error> {
        let body = self.tok;
        let stmt = self.substatement(ast)?;
        if let Some(lints) = &mut self.lints {
            lints.nested_else = true;
            if body.kind == TokenKind::Semi {
                self.lint_empty_body(body.start, "an 'else'");
            }
        }
        Ok(stmt)
    }

    fn stmt(&mut self, ast: &mut Ast) -> Result<StmtId, Error> {
        self.enter()?;
        let tok = self.tok;
        let block = matches!(
            tok.kind,
            TokenKind::LBrace
                | TokenKind::KwIf
                | TokenKind::KwSwitch
                | TokenKind::KwWhile
                | TokenKind::KwDo
                | TokenKind::KwFor
        );
        if block {
            self.push_scope();
        }
        // A jump across an expression could bypass restoration of
        // temporaries pushed by the enclosing operation.
        if self.in_stmt_expr
            && (matches!(tok.kind, TokenKind::KwGoto | TokenKind::KwReturn)
                || matches!(tok.kind, TokenKind::KwCase | TokenKind::KwDefault)
                    && self.switch.is_none()
                || matches!(tok.kind, TokenKind::KwBreak | TokenKind::KwContinue)
                    && self.loop_depth == 0
                    && self.switch.is_none()
                || tok.kind == TokenKind::Ident && self.peek_kind()? == TokenKind::Colon)
        {
            return Err(Error::at(
                tok.start,
                "jump or label in statement expression",
            ));
        }
        let mut folded = None;
        let stmt = match tok.kind {
            TokenKind::Semi => {
                self.bump()?;
                Stmt::Empty
            }
            TokenKind::LBrace => {
                self.bump()?;
                let items = self.block_items(ast)?;
                self.bump()?;
                if let Some(lints) = &mut self.lints {
                    lints.nested_else = false;
                }
                Stmt::Block(items)
            }
            TokenKind::KwReturn => {
                self.bump()?;
                if self.return_ty == Ty::VOID {
                    if self.eat(TokenKind::Semi)? {
                        Stmt::Return(ast.add_expr(Expr::Int(0)))
                    } else {
                        let value = self.expr(ast)?;
                        if value.ty != Ty::VOID {
                            return Err(Error::at(
                                tok.start,
                                "'return' with a value in a void function",
                            ));
                        }
                        self.expect(TokenKind::Semi, "';'")?;
                        Stmt::Return(value.id)
                    }
                } else {
                    if self.tok.kind == TokenKind::Semi {
                        return Err(Error::at(
                            tok.start,
                            "'return' without a value in a non-void function",
                        ));
                    }
                    let pos = self.tok.start;
                    let value = self.expr(ast)?;
                    let value = self.convert(ast, self.return_ty, value, pos)?;
                    self.expect(TokenKind::Semi, "';'")?;
                    Stmt::Return(value.id)
                }
            }
            TokenKind::KwIf => {
                self.bump()?;
                let cond = self.condition(ast)?;
                let labels = self.label_definitions;
                let body = self.tok;
                if let Some(lints) = &mut self.lints {
                    lints.nested_else = false;
                }
                let then = self.substatement(ast)?;
                if self.lints.is_some() {
                    self.lint_if(tok, body);
                }
                let otherwise = match self.eat(TokenKind::KwElse)? {
                    true => Some(self.else_body(ast)?),
                    false => None,
                };
                // Disabled features need no link-time definitions. A goto
                // or case can still enter either arm past the condition.
                match constants::integer(ast, cond.id) {
                    Some(0) if labels == self.label_definitions => {
                        folded = otherwise;
                        otherwise.map_or(Stmt::Empty, |id| ast.stmt(id))
                    }
                    Some(_) if labels == self.label_definitions => {
                        folded = Some(then);
                        ast.stmt(then)
                    }
                    _ => Stmt::If(cond.id, then, otherwise),
                }
            }
            TokenKind::KwWhile => {
                self.bump()?;
                let cond = self.condition(ast)?;
                let body = self.loop_body(ast)?;
                Stmt::While(cond.id, body)
            }
            TokenKind::KwDo => {
                let empty = self.bump().map(|_| self.tok)?;
                let body = self.loop_body(ast)?;
                if let Some(lints) = &mut self.lints {
                    lints.nested_else = false;
                    if empty.kind == TokenKind::Semi {
                        self.lint_empty_body(empty.start, "'do'");
                    }
                }
                let pos = self.expect(TokenKind::KwWhile, "'while'")?.start;
                let cond = self.condition(ast)?;
                if self.debug {
                    ast.positions.set_expr(cond.id, pos);
                }
                self.expect(TokenKind::Semi, "';'")?;
                Stmt::DoWhile(body, cond.id)
            }
            TokenKind::KwFor => self.for_stmt(ast)?,
            TokenKind::KwSwitch => self.switch_stmt(ast)?,
            TokenKind::KwCase | TokenKind::KwDefault => self.case_stmt(ast)?,
            TokenKind::KwGoto => {
                self.bump()?;
                if self.tok.kind == TokenKind::Star {
                    self.computed_goto(ast)?
                } else {
                    let name = self.expect(TokenKind::Ident, "a label name")?;
                    self.expect(TokenKind::Semi, "';'")?;
                    let id = self.named_label(ast, name, false)?;
                    self.vla_goto(ast, name, id)
                }
            }
            TokenKind::Ident if self.peek_kind()? == TokenKind::Colon => {
                self.bump()?;
                self.bump()?;
                let label = self.named_label(ast, tok, true)?;
                Stmt::Label(label, self.stmt(ast)?)
            }
            TokenKind::Ident if self.starts_assembly()? => self.assembly(ast)?,
            TokenKind::KwBreak | TokenKind::KwContinue => {
                if self.loop_depth == 0 {
                    if tok.kind == TokenKind::KwContinue {
                        return Err(Error::at(tok.start, "'continue' outside of a loop"));
                    }
                    if self.switch.is_none() {
                        return Err(Error::at(tok.start, "'break' outside of a loop or switch"));
                    }
                }
                self.bump()?;
                self.expect(TokenKind::Semi, "';'")?;
                let (jump, target) = if tok.kind == TokenKind::KwBreak {
                    (Stmt::Break, self.vlas.break_to)
                } else {
                    (Stmt::Continue, self.vlas.continue_to)
                };
                self.exit_vla_scope(ast, jump, target, true)
            }
            _ if tok.kind != TokenKind::KwExtension && self.starts_type() => {
                return Err(Error::at(
                    tok.start,
                    "expected a statement, found a declaration",
                ));
            }
            _ => {
                let value = self.expr(ast)?;
                if self.lints.is_some() && self.tok.kind == TokenKind::Semi {
                    self.lint_statement(ast, value, tok);
                }
                self.expect(TokenKind::Semi, "';'")?;
                Stmt::Expr(value.id)
            }
        };
        let stmt = if block {
            let outer = self.scopes.last().unwrap().vla;
            let stmt = self.exit_vla_scope(ast, stmt, outer, false);
            self.pop_scope();
            stmt
        } else {
            stmt
        };
        self.depth -= 1;
        let id = ast.add_stmt(stmt);
        if self.debug {
            // The statements in a block have positions of their own.
            let pos = match folded {
                Some(branch) => ast.positions.stmt(branch),
                None => (tok.kind != TokenKind::LBrace).then_some(tok.start),
            };
            ast.positions.set_stmt(id, pos);
        }
        Ok(id)
    }

    fn starts_assembly(&mut self) -> Result<bool, Error> {
        use TokenKind::*;
        Ok(matches!(self.text(self.tok), "asm" | "__asm__" | "__asm")
            && matches!(self.peek_kind()?, KwVolatile | LParen))
    }

    // Loads and stores are emitted in statement order. An empty compiler
    // barrier needs no machine instruction, whatever it clobbers.
    fn assembly(&mut self, ast: &mut Ast) -> Result<Stmt, Error> {
        use TokenKind::*;
        let pos = self.bump()?.start;
        self.eat(KwVolatile)?;
        self.expect(LParen, "'('")?;
        let stmt = match self.text(self.tok) {
            "\"\"" => Stmt::Empty,
            "\"pause\"" => Stmt::Expr(ast.add_expr(Expr::Pause)),
            _ => return Err(unsupported_assembly(pos)),
        };
        self.bump()?;
        let mut colons = 0;
        while self.eat(Colon)? {
            colons += 1;
        }
        // No operands may appear before the list of clobbers.
        while colons == 3 && matches!(self.text(self.tok), "\"memory\"" | "\"cc\"") {
            self.bump()?;
            if !self.eat(Comma)? {
                break;
            }
        }
        if colons > 3 || self.tok.kind != RParen {
            return Err(unsupported_assembly(pos));
        }
        self.bump()?;
        self.expect(Semi, "';'")?;
        Ok(stmt)
    }

    /// Parses a `for` statement, starting at the `for`.
    fn for_stmt(&mut self, ast: &mut Ast) -> Result<Stmt, Error> {
        self.bump()?;
        self.expect(TokenKind::LParen, "'('")?;

        let init = if self.starts_type() {
            Some(self.declaration(ast)?)
        } else if self.eat(TokenKind::Semi)? {
            None
        } else {
            let value = self.expr(ast)?;
            if self.lints.is_some() {
                self.lint_unused(ast, value);
            }
            self.expect(TokenKind::Semi, "';'")?;
            Some(ast.add_stmt(Stmt::Expr(value.id)))
        };
        let cond = match self.tok.kind {
            TokenKind::Semi => None,
            _ => {
                let pos = self.tok.start;
                let value = self.expr(ast)?;
                if self.lints.is_some() {
                    self.lint_condition(pos);
                }
                let cond = self.truth(ast, value, pos)?.id;
                if self.debug {
                    ast.positions.set_expr(cond, pos);
                }
                Some(cond)
            }
        };
        self.expect(TokenKind::Semi, "';'")?;
        let step = match self.tok.kind {
            TokenKind::RParen => None,
            _ => {
                let pos = self.tok.start;
                let value = self.expr(ast)?;
                if self.lints.is_some() {
                    self.lint_unused(ast, value);
                }
                if self.debug {
                    ast.positions.set_expr(value.id, pos);
                }
                Some(value.id)
            }
        };
        self.expect(TokenKind::RParen, "')'")?;
        let body = self.loop_body(ast)?;

        Ok(Stmt::For {
            init,
            cond,
            step,
            body,
        })
    }

    fn loop_body(&mut self, ast: &mut Ast) -> Result<StmtId, Error> {
        self.loop_depth += 1;
        let outer = (self.vlas.break_to, self.vlas.continue_to);
        self.vlas.break_to = self.vlas.active;
        self.vlas.continue_to = self.vlas.active;
        let body = self.substatement(ast)?;
        (self.vlas.break_to, self.vlas.continue_to) = outer;
        self.loop_depth -= 1;
        Ok(body)
    }

    fn finish_paren_expr(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let value = self.expr(ast)?;
        self.expect(TokenKind::RParen, "')'")?;
        Ok(value)
    }

    fn condition(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let pos = self.expect(TokenKind::LParen, "'('")?.start;
        let start = self.tok.start;
        let value = self.expr(ast)?;
        if self.lints.is_some() {
            self.lint_condition(start);
        }
        self.expect(TokenKind::RParen, "')'")?;
        self.truth(ast, value, pos)
    }

    // Tokens

    /// Goes one nesting level deeper. The caller subtracts from `depth` again
    /// when it is done; after an error nobody looks at `depth` any more.
    fn enter(&mut self) -> Result<(), Error> {
        self.enter_at(self.tok.start)
    }

    fn enter_at(&mut self, pos: u32) -> Result<(), Error> {
        self.depth += 1;
        Self::check_depth(self.depth, pos)
    }

    fn check_depth(depth: u32, pos: u32) -> Result<(), Error> {
        if depth > MAX_DEPTH {
            return Err(Error::at(
                pos,
                format!("nesting is too deep: the limit is {MAX_DEPTH} levels"),
            ));
        }
        Ok(())
    }

    /// Consumes the current token and returns it.
    fn bump(&mut self) -> Result<Token, Error> {
        let tok = self.tok;
        self.tok = self.lexer.next_token()?;
        Ok(tok)
    }

    /// Consumes the current token if it is of `kind`.
    fn eat(&mut self, kind: TokenKind) -> Result<bool, Error> {
        if self.tok.kind != kind {
            return Ok(false);
        }
        self.bump()?;
        Ok(true)
    }

    fn expect(&mut self, kind: TokenKind, what: &str) -> Result<Token, Error> {
        if self.tok.kind == kind {
            return self.bump();
        }
        Err(self.unexpected(what))
    }

    /// The error for finding the current token where `what` should be.
    #[cold]
    fn unexpected(&self, what: &str) -> Error {
        self.unexpected_at(self.tok, what)
    }

    #[cold]
    fn unexpected_at(&self, tok: Token, what: &str) -> Error {
        let msg = match tok.kind {
            TokenKind::Eof => format!("expected {what}, found end of file"),
            TokenKind::KwOther => format!("'{}' is not supported yet", self.text(tok)),
            _ => format!("expected {what}, found '{}'", self.text(tok)),
        };
        Error::at(tok.start, msg).ask(Question::Expected(what.into()))
    }

    fn text(&self, tok: Token) -> &'a str {
        let bytes = self.lexer.bytes(tok);
        std::str::from_utf8(bytes).expect("token text is UTF-8")
    }
}

enum Infix {
    Op(BinaryOp),
    LogicalAnd,
    LogicalOr,
}

/// The binary operator a token stands for and its precedence. Higher binds
/// tighter.
fn infix_op(kind: TokenKind) -> Option<(Infix, u8)> {
    use BinaryOp::*;
    Some(match kind {
        TokenKind::PipePipe => (Infix::LogicalOr, 1),
        TokenKind::AmpAmp => (Infix::LogicalAnd, 2),
        TokenKind::Pipe => (Infix::Op(BitOr), 3),
        TokenKind::Caret => (Infix::Op(BitXor), 4),
        TokenKind::Amp => (Infix::Op(BitAnd), 5),
        TokenKind::EqEq => (Infix::Op(Eq), 6),
        TokenKind::Ne => (Infix::Op(Ne), 6),
        TokenKind::Lt => (Infix::Op(Lt), 7),
        TokenKind::Le => (Infix::Op(Le), 7),
        TokenKind::Gt => (Infix::Op(Gt), 7),
        TokenKind::Ge => (Infix::Op(Ge), 7),
        TokenKind::Shl => (Infix::Op(Shl), 8),
        TokenKind::Shr => (Infix::Op(Shr), 8),
        TokenKind::Plus => (Infix::Op(Add), 9),
        TokenKind::Minus => (Infix::Op(Sub), 9),
        TokenKind::Star => (Infix::Op(Mul), 10),
        TokenKind::Slash => (Infix::Op(Div), 10),
        TokenKind::Percent => (Infix::Op(Rem), 10),
        _ => return None,
    })
}

/// For an assignment operator, the arithmetic it does first: `None` for a
/// plain `=`.
fn assign_op(kind: TokenKind) -> Option<Option<BinaryOp>> {
    use BinaryOp::*;
    Some(match kind {
        TokenKind::Assign => None,
        TokenKind::PlusEq => Some(Add),
        TokenKind::MinusEq => Some(Sub),
        TokenKind::StarEq => Some(Mul),
        TokenKind::SlashEq => Some(Div),
        TokenKind::PercentEq => Some(Rem),
        TokenKind::ShlEq => Some(Shl),
        TokenKind::ShrEq => Some(Shr),
        TokenKind::AmpEq => Some(BitAnd),
        TokenKind::PipeEq => Some(BitOr),
        TokenKind::CaretEq => Some(BitXor),
        _ => return None,
    })
}

/// "1 argument", "2 arguments".
fn plural(n: usize, noun: &str) -> String {
    match n {
        1 => format!("1 {noun}"),
        _ => format!("{n} {noun}s"),
    }
}

/// The preprocessor and language proper share the spelling rules but
/// evaluate literals at different widths.
pub(crate) fn integer_literal(text: &str) -> Result<(u64, &str), String> {
    let body = text.trim_end_matches(['u', 'U', 'l', 'L']);
    let suffix = &text[body.len()..];
    // One unsigned suffix can precede or follow a long suffix. Both
    // letters in a long long suffix must have the same case.
    let longs = suffix
        .strip_prefix(['u', 'U'])
        .or_else(|| suffix.strip_suffix(['u', 'U']))
        .unwrap_or(suffix);
    if !matches!(longs, "" | "l" | "L" | "ll" | "LL") {
        return Err(format!("invalid suffix '{suffix}' on integer constant"));
    }

    let (radix, digits) = if let Some(hex) = body.strip_prefix("0x").or(body.strip_prefix("0X")) {
        (16, hex)
    } else if body.len() > 1 && body.starts_with('0') {
        (8, &body[1..])
    } else {
        (10, body)
    };

    use std::num::IntErrorKind;
    let value = u64::from_str_radix(digits, radix).map_err(|e| match e.kind() {
        IntErrorKind::PosOverflow => "integer constant is too large".to_string(),
        _ => {
            let kind = match radix {
                16 => "hexadecimal",
                8 => "octal",
                _ => "decimal",
            };
            format!("invalid {kind} integer constant '{text}'")
        }
    })?;

    Ok((value, suffix))
}

fn unsupported_assembly(pos: u32) -> Error {
    Error::at(
        pos,
        "only an empty asm memory barrier and \"pause\" are supported",
    )
}
