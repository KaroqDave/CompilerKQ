//! Recursive-descent parser. It also does the checking that needs names:
//! every variable is resolved to its place in the stack frame and every
//! call to the function it names, so the tree it builds contains no names.
//!
//! The grammar so far, where every type is `int`:
//!
//! ```text
//! program     := (prototype | function)*
//! prototype   := "int" identifier "(" params ")" ";"
//! function    := "int" identifier "(" params ")" "{" block-item* "}"
//! params      := "void"? | "int" identifier? ("," "int" identifier?)*
//! block-item  := declaration | stmt
//! declaration := "int" declarator ("," declarator)* ";"
//! declarator  := identifier ("=" assignment)?
//! stmt        := ";" | expr ";" | "{" block-item* "}" | "return" expr ";"
//!              | "if" "(" expr ")" stmt ("else" stmt)?
//!              | "while" "(" expr ")" stmt
//!              | "do" stmt "while" "(" expr ")" ";"
//!              | "for" "(" (declaration | expr? ";") expr? ";" expr? ")" stmt
//!              | "break" ";" | "continue" ";"
//! expr        := assignment ("," assignment)*
//! assignment  := conditional | variable assign-op assignment
//! conditional := binary ("?" expr ":" conditional)?
//! binary      := unary (binary-op unary)*        by precedence, see `infix_op`
//! unary       := ("+" | "-" | "~" | "!" | "++" | "--") unary | postfix
//! postfix     := primary ("++" | "--")*
//! primary     := integer-constant | variable | "(" expr ")"
//!              | identifier "(" (assignment ("," assignment)*)? ")"
//! ```

use std::collections::HashMap;

use crate::ast::{
    Ast, BinaryOp, Expr, ExprId, FuncId, Function, INT_SIZE, REGISTER_ARGS, Slot, Stmt, StmtId,
    StmtList, UnaryOp,
};
use crate::diag::Error;
use crate::lexer::{Lexer, Token, TokenKind};

/// How deep expressions and statements may nest, counting each operator in a
/// chain such as `a + b + c` as one level. Parsing and code generation
/// recurse once per level, so this bounds the stack they use.
pub const MAX_DEPTH: u32 = 10_000;

/// Largest stack frame a function may have, in bytes.
const MAX_FRAME: u32 = 1 << 30;

pub struct Parser<'a> {
    src: &'a [u8],
    lexer: Lexer<'a>,
    /// The token being looked at; not consumed yet.
    tok: Token,

    funcs: Vec<FuncInfo<'a>>,
    func_ids: HashMap<&'a str, FuncId>,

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
    /// Current nesting, checked against `MAX_DEPTH`.
    depth: u32,

    // Lists under construction, shared by all nesting levels.
    pending_exprs: Vec<ExprId>,
    pending_stmts: Vec<StmtId>,
}

// Left-associative operators wrap trees after parsing their operands. Keep
// the height only while building the tree; code generation needs just the id.
struct ParsedExpr {
    id: ExprId,
    height: u32,
}

struct FuncInfo<'a> {
    name: &'a str,
    params: u32,
    defined: bool,
    /// Position of the first call, for reporting a function that is called
    /// but never defined.
    first_call: Option<u32>,
}

struct Local<'a> {
    name: &'a str,
    slot: Slot,
}

/// What to restore when a scope ends.
struct Scope {
    locals_len: usize,
    frame_used: u32,
}

impl<'a> Parser<'a> {
    pub fn new(src: &'a [u8]) -> Result<Self, Error> {
        let mut lexer = Lexer::new(src);
        let tok = lexer.next_token()?;
        Ok(Parser {
            src,
            lexer,
            tok,
            funcs: Vec::new(),
            func_ids: HashMap::new(),
            locals: Vec::new(),
            scopes: Vec::new(),
            frame_used: 0,
            frame_max: 0,
            loop_depth: 0,
            depth: 0,
            pending_exprs: Vec::new(),
            pending_stmts: Vec::new(),
        })
    }

    /// Parses up to and including the next function definition, building its
    /// tree in `ast`, which is cleared first. Returns `None` at the end of
    /// the file.
    pub fn next_function(&mut self, ast: &mut Ast) -> Result<Option<Function>, Error> {
        loop {
            match self.tok.kind {
                TokenKind::Eof => return Ok(None),
                TokenKind::KwInt => self.bump()?,
                TokenKind::KwVoid => {
                    return Err(Error::at(
                        self.tok.start,
                        "functions returning 'void' are not supported yet",
                    ));
                }
                _ => return Err(self.unexpected("a function")),
            };
            let name_tok = self.expect(TokenKind::Ident, "a function name")?;
            let name = self.text(name_tok);
            if matches!(
                self.tok.kind,
                TokenKind::Semi | TokenKind::Assign | TokenKind::Comma
            ) {
                return Err(Error::at(
                    name_tok.start,
                    "global variables are not supported yet",
                ));
            }
            self.expect(TokenKind::LParen, "'('")?;

            self.locals.clear();
            self.scopes.clear();
            self.frame_used = 0;
            self.frame_max = 0;
            self.push_scope();
            let params = self.params()?;
            if name == "main" && params != 0 {
                return Err(Error::at(
                    name_tok.start,
                    "parameters of 'main' are not supported yet",
                ));
            }
            let id = self.declare_function(name, name_tok.start, params)?;

            if self.eat(TokenKind::Semi)? {
                continue;
            }
            self.expect(TokenKind::LBrace, "'{' or ';'")?;
            let info = &mut self.funcs[id.0 as usize];
            if info.defined {
                return Err(Error::at(
                    name_tok.start,
                    format!("redefinition of '{name}'"),
                ));
            }
            // Defined from here on, so that the body can call it.
            info.defined = true;

            ast.clear();
            // The parameters and the outermost block share one scope.
            let body = self.block_items(ast)?;
            return Ok(Some(Function {
                id,
                is_main: name == "main",
                params,
                frame_size: self.frame_max.next_multiple_of(16),
                body,
            }));
        }
    }

    /// Call after the last function. Returns the id of `main`.
    pub fn finish(&self) -> Result<FuncId, Error> {
        for info in &self.funcs {
            if let (false, Some(pos)) = (info.defined, info.first_call) {
                return Err(Error::at(
                    pos,
                    format!("function '{}' is declared but never defined", info.name),
                ));
            }
        }
        match self.func_ids.get("main") {
            Some(&id) if self.funcs[id.0 as usize].defined => Ok(id),
            _ => Err(Error::global("no 'main' function defined")),
        }
    }

    /// Parses a parameter list after its `(`, up to and including the `)`.
    /// Declares the named parameters and returns how many there are.
    fn params(&mut self) -> Result<u32, Error> {
        // `()` is taken to mean `(void)`, as in C23.
        if self.eat(TokenKind::RParen)? {
            return Ok(0);
        }
        if self.eat(TokenKind::KwVoid)? {
            self.expect(TokenKind::RParen, "')'")?;
            return Ok(0);
        }

        let mut count: u32 = 0;
        loop {
            let type_tok = self.expect(TokenKind::KwInt, "a parameter type")?;
            let slot = if count < REGISTER_ARGS {
                self.new_slot(type_tok.start)?
            } else {
                let offset = 16 + 8 * i64::from(count - REGISTER_ARGS);
                Slot::try_from(offset)
                    .map_err(|_| Error::at(type_tok.start, "too many parameters"))?
            };
            if self.tok.kind == TokenKind::Ident {
                let name_tok = self.bump()?;
                self.add_local(name_tok, slot)?;
            }
            count += 1;
            if !self.eat(TokenKind::Comma)? {
                break;
            }
        }
        self.expect(TokenKind::RParen, "')'")?;
        Ok(count)
    }

    fn declare_function(&mut self, name: &'a str, pos: u32, params: u32) -> Result<FuncId, Error> {
        if let Some(&id) = self.func_ids.get(name) {
            let before = self.funcs[id.0 as usize].params;
            if before != params {
                return Err(Error::at(
                    pos,
                    format!(
                        "conflicting declarations of '{name}': {} here, {} before",
                        plural(params as usize, "parameter"),
                        plural(before as usize, "parameter"),
                    ),
                ));
            }
            return Ok(id);
        }
        let id = FuncId(self.funcs.len() as u32);
        self.funcs.push(FuncInfo {
            name,
            params,
            defined: false,
            first_call: None,
        });
        self.func_ids.insert(name, id);
        Ok(id)
    }

    // Scopes and variables

    fn push_scope(&mut self) {
        self.scopes.push(Scope {
            locals_len: self.locals.len(),
            frame_used: self.frame_used,
        });
    }

    /// Ends the innermost scope. Its variables' slots become free for the
    /// scopes that follow.
    fn pop_scope(&mut self) {
        let scope = self.scopes.pop().expect("a scope is open");
        self.locals.truncate(scope.locals_len);
        self.frame_used = scope.frame_used;
    }

    /// Reserves room for one more `int` in the frame.
    fn new_slot(&mut self, pos: u32) -> Result<Slot, Error> {
        self.frame_used += INT_SIZE;
        if self.frame_used > MAX_FRAME {
            return Err(Error::at(pos, "function has too many variables"));
        }
        self.frame_max = self.frame_max.max(self.frame_used);
        Ok(-(self.frame_used as Slot))
    }

    /// Brings a variable into the innermost scope.
    fn add_local(&mut self, name_tok: Token, slot: Slot) -> Result<(), Error> {
        let name = self.text(name_tok);
        let scope_start = self.scopes.last().expect("a scope is open").locals_len;
        if self.locals[scope_start..].iter().any(|l| l.name == name) {
            return Err(Error::at(
                name_tok.start,
                format!("redefinition of '{name}'"),
            ));
        }
        self.locals.push(Local { name, slot });
        Ok(())
    }

    fn find_local(&self, name: &str) -> Option<Slot> {
        self.locals
            .iter()
            .rev()
            .find(|l| l.name == name)
            .map(|l| l.slot)
    }

    // Statements

    /// Parses declarations and statements after a `{`, up to and including
    /// the `}`.
    fn block_items(&mut self, ast: &mut Ast) -> Result<StmtList, Error> {
        let base = self.pending_stmts.len();
        while !self.eat(TokenKind::RBrace)? {
            let item = match self.tok.kind {
                TokenKind::Eof => return Err(self.unexpected("'}'")),
                TokenKind::KwInt => self.declaration(ast)?,
                _ => self.stmt(ast)?,
            };
            self.pending_stmts.push(item);
        }
        let list = ast.add_stmt_list(&self.pending_stmts[base..]);
        self.pending_stmts.truncate(base);
        Ok(list)
    }

    /// Parses a declaration, starting at its `int`. The result is the
    /// statement that runs its initialisers.
    fn declaration(&mut self, ast: &mut Ast) -> Result<StmtId, Error> {
        self.bump()?;
        let base = self.pending_stmts.len();
        loop {
            let name_tok = self.expect(TokenKind::Ident, "a variable name")?;
            if self.tok.kind == TokenKind::LParen {
                return Err(Error::at(
                    name_tok.start,
                    "function declarations inside a function are not supported yet",
                ));
            }
            // In scope from here on, its own initialiser included.
            let slot = self.new_slot(name_tok.start)?;
            self.add_local(name_tok, slot)?;
            if self.eat(TokenKind::Assign)? {
                let value = self.assignment(ast)?;
                let assign = ast.add_expr(Expr::Assign(slot, value.id));
                self.pending_stmts.push(ast.add_stmt(Stmt::Expr(assign)));
            }
            if !self.eat(TokenKind::Comma)? {
                break;
            }
        }
        self.expect(TokenKind::Semi, "';'")?;

        let stmt = match self.pending_stmts[base..] {
            [] => ast.add_stmt(Stmt::Empty),
            [only] => only,
            ref several => {
                let list = ast.add_stmt_list(several);
                ast.add_stmt(Stmt::Block(list))
            }
        };
        self.pending_stmts.truncate(base);
        Ok(stmt)
    }

    fn stmt(&mut self, ast: &mut Ast) -> Result<StmtId, Error> {
        self.enter()?;
        let tok = self.tok;
        let stmt = match tok.kind {
            TokenKind::Semi => {
                self.bump()?;
                Stmt::Empty
            }
            TokenKind::LBrace => {
                self.bump()?;
                self.push_scope();
                let items = self.block_items(ast)?;
                self.pop_scope();
                Stmt::Block(items)
            }
            TokenKind::KwReturn => {
                self.bump()?;
                if self.tok.kind == TokenKind::Semi {
                    return Err(Error::at(
                        tok.start,
                        "'return' without a value in a function returning 'int'",
                    ));
                }
                let value = self.expr(ast)?;
                self.expect(TokenKind::Semi, "';'")?;
                Stmt::Return(value.id)
            }
            TokenKind::KwIf => {
                self.bump()?;
                let cond = self.paren_expr(ast)?;
                let then = self.stmt(ast)?;
                let otherwise = match self.eat(TokenKind::KwElse)? {
                    true => Some(self.stmt(ast)?),
                    false => None,
                };
                Stmt::If(cond.id, then, otherwise)
            }
            TokenKind::KwWhile => {
                self.bump()?;
                let cond = self.paren_expr(ast)?;
                let body = self.loop_body(ast)?;
                Stmt::While(cond.id, body)
            }
            TokenKind::KwDo => {
                self.bump()?;
                let body = self.loop_body(ast)?;
                self.expect(TokenKind::KwWhile, "'while'")?;
                let cond = self.paren_expr(ast)?;
                self.expect(TokenKind::Semi, "';'")?;
                Stmt::DoWhile(body, cond.id)
            }
            TokenKind::KwFor => self.for_stmt(ast)?,
            TokenKind::KwBreak | TokenKind::KwContinue => {
                if self.loop_depth == 0 {
                    return Err(Error::at(
                        tok.start,
                        format!("'{}' outside of a loop", self.text(tok)),
                    ));
                }
                self.bump()?;
                self.expect(TokenKind::Semi, "';'")?;
                match tok.kind {
                    TokenKind::KwBreak => Stmt::Break,
                    _ => Stmt::Continue,
                }
            }
            TokenKind::KwInt => {
                return Err(Error::at(
                    tok.start,
                    "expected a statement, found a declaration",
                ));
            }
            _ => {
                let value = self.expr(ast)?;
                self.expect(TokenKind::Semi, "';'")?;
                Stmt::Expr(value.id)
            }
        };
        self.depth -= 1;
        Ok(ast.add_stmt(stmt))
    }

    /// Parses a `for` statement, starting at the `for`.
    fn for_stmt(&mut self, ast: &mut Ast) -> Result<Stmt, Error> {
        self.bump()?;
        self.expect(TokenKind::LParen, "'('")?;
        // A variable declared in the first clause lives until the loop ends.
        self.push_scope();

        let init = if self.tok.kind == TokenKind::KwInt {
            Some(self.declaration(ast)?)
        } else if self.eat(TokenKind::Semi)? {
            None
        } else {
            let value = self.expr(ast)?;
            self.expect(TokenKind::Semi, "';'")?;
            Some(ast.add_stmt(Stmt::Expr(value.id)))
        };
        let cond = match self.tok.kind {
            TokenKind::Semi => None,
            _ => Some(self.expr(ast)?.id),
        };
        self.expect(TokenKind::Semi, "';'")?;
        let step = match self.tok.kind {
            TokenKind::RParen => None,
            _ => Some(self.expr(ast)?.id),
        };
        self.expect(TokenKind::RParen, "')'")?;
        let body = self.loop_body(ast)?;

        self.pop_scope();
        Ok(Stmt::For {
            init,
            cond,
            step,
            body,
        })
    }

    fn loop_body(&mut self, ast: &mut Ast) -> Result<StmtId, Error> {
        self.loop_depth += 1;
        let body = self.stmt(ast)?;
        self.loop_depth -= 1;
        Ok(body)
    }

    fn paren_expr(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        self.expect(TokenKind::LParen, "'('")?;
        let value = self.expr(ast)?;
        self.expect(TokenKind::RParen, "')'")?;
        Ok(value)
    }

    // Expressions

    fn node(&self, ast: &mut Ast, expr: Expr, height: u32) -> Result<ParsedExpr, Error> {
        self.check_depth(self.depth + height)?;
        Ok(ParsedExpr {
            id: ast.add_expr(expr),
            height,
        })
    }

    fn expr(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let mut left = self.assignment(ast)?;
        while self.eat(TokenKind::Comma)? {
            let right = self.assignment(ast)?;
            let height = 1 + left.height.max(right.height);
            left = self.node(ast, Expr::Comma(left.id, right.id), height)?;
        }
        Ok(left)
    }

    fn assignment(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        self.enter()?;
        let mut result = self.conditional(ast)?;
        if let Some(op) = assign_op(self.tok.kind) {
            let Expr::Local(slot) = ast.expr(result.id) else {
                return Err(Error::at(
                    self.tok.start,
                    "the left side of an assignment must be a variable",
                ));
            };
            self.bump()?;
            let value = self.assignment(ast)?;
            let expr = match op {
                None => Expr::Assign(slot, value.id),
                Some(op) => Expr::AssignOp(op, slot, value.id),
            };
            result = self.node(ast, expr, 1 + value.height)?;
        }
        self.depth -= 1;
        Ok(result)
    }

    fn conditional(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let cond = self.binary(ast, 1)?;
        if !self.eat(TokenKind::Question)? {
            return Ok(cond);
        }
        let then = self.expr(ast)?;
        self.expect(TokenKind::Colon, "':'")?;
        self.enter()?;
        let otherwise = self.conditional(ast)?;
        self.depth -= 1;
        let height = 1 + cond.height.max(then.height).max(otherwise.height);
        self.node(
            ast,
            Expr::Conditional(cond.id, then.id, otherwise.id),
            height,
        )
    }

    /// Parses a run of binary operators of precedence `min_prec` or higher.
    fn binary(&mut self, ast: &mut Ast, min_prec: u8) -> Result<ParsedExpr, Error> {
        let mut left = self.unary(ast)?;
        while let Some((op, prec)) = infix_op(self.tok.kind) {
            if prec < min_prec {
                break;
            }
            self.enter()?;
            self.bump()?;
            // All binary operators group left to right, so the right operand
            // only takes operators that bind tighter.
            let right = self.binary(ast, prec + 1)?;
            self.depth -= 1;
            let height = 1 + left.height.max(right.height);
            let expr = match op {
                Infix::Op(op) => Expr::Binary(op, left.id, right.id),
                Infix::LogicalAnd => Expr::LogicalAnd(left.id, right.id),
                Infix::LogicalOr => Expr::LogicalOr(left.id, right.id),
            };
            left = self.node(ast, expr, height)?;
        }
        Ok(left)
    }

    fn unary(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let tok = self.tok;
        let op = match tok.kind {
            TokenKind::Plus => UnaryOp::Plus,
            TokenKind::Minus => UnaryOp::Negate,
            TokenKind::Tilde => UnaryOp::BitNot,
            TokenKind::Bang => UnaryOp::LogicalNot,
            TokenKind::PlusPlus | TokenKind::MinusMinus => {
                self.bump()?;
                let operand = self.unary_operand(ast)?;
                return self.increment(ast, operand, tok, false);
            }
            _ => return self.postfix(ast),
        };
        self.bump()?;
        let operand = self.unary_operand(ast)?;

        // A negative constant is one value, not an operation.
        if let (UnaryOp::Negate, Expr::Int(value)) = (op, ast.expr(operand.id)) {
            return self.node(ast, Expr::Int(value.wrapping_neg()), 0);
        }
        self.node(ast, Expr::Unary(op, operand.id), 1 + operand.height)
    }

    fn unary_operand(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        self.enter()?;
        let operand = self.unary(ast)?;
        self.depth -= 1;
        Ok(operand)
    }

    fn postfix(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let mut value = self.primary(ast)?;
        while matches!(self.tok.kind, TokenKind::PlusPlus | TokenKind::MinusMinus) {
            let tok = self.bump()?;
            value = self.increment(ast, value, tok, true)?;
        }
        Ok(value)
    }

    /// Builds `++`/`--` (the token `op`) applied to `operand`.
    fn increment(
        &mut self,
        ast: &mut Ast,
        operand: ParsedExpr,
        op: Token,
        postfix: bool,
    ) -> Result<ParsedExpr, Error> {
        let Expr::Local(slot) = ast.expr(operand.id) else {
            return Err(Error::at(
                op.start,
                format!("the operand of '{}' must be a variable", self.text(op)),
            ));
        };
        let delta = match op.kind {
            TokenKind::PlusPlus => 1,
            _ => -1,
        };
        let expr = Expr::Increment {
            slot,
            delta,
            postfix,
        };
        self.node(ast, expr, 1)
    }

    fn primary(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let tok = self.tok;
        match tok.kind {
            TokenKind::Int => {
                self.bump()?;
                let value = int_value(self.text(tok)).map_err(|msg| Error::at(tok.start, msg))?;
                self.node(ast, Expr::Int(value), 0)
            }
            TokenKind::LParen => self.paren_expr(ast),
            TokenKind::Ident => {
                self.bump()?;
                let name = self.text(tok);
                let is_call = self.tok.kind == TokenKind::LParen;
                // A variable hides a function of the same name.
                if let Some(slot) = self.find_local(name) {
                    if is_call {
                        return Err(Error::at(
                            tok.start,
                            format!("'{name}' is a variable, not a function"),
                        ));
                    }
                    return self.node(ast, Expr::Local(slot), 0);
                }
                match (self.func_ids.get(name), is_call) {
                    (Some(&func), true) => self.call(ast, func, tok),
                    (Some(_), false) => Err(Error::at(
                        tok.start,
                        format!(
                            "function '{name}' used as a value; \
                             function pointers are not supported yet"
                        ),
                    )),
                    (None, true) => Err(Error::at(
                        tok.start,
                        format!("call to undeclared function '{name}'"),
                    )),
                    (None, false) => Err(Error::at(
                        tok.start,
                        format!("use of undeclared variable '{name}'"),
                    )),
                }
            }
            _ => Err(self.unexpected("an expression")),
        }
    }

    /// Parses the arguments of a call to `func`, starting at the `(`.
    fn call(&mut self, ast: &mut Ast, func: FuncId, name_tok: Token) -> Result<ParsedExpr, Error> {
        self.bump()?;
        let base = self.pending_exprs.len();
        let mut height = 1;
        if !self.eat(TokenKind::RParen)? {
            loop {
                let arg = self.assignment(ast)?;
                height = height.max(1 + arg.height);
                self.pending_exprs.push(arg.id);
                if !self.eat(TokenKind::Comma)? {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "')'")?;
        }

        let given = self.pending_exprs.len() - base;
        let info = &mut self.funcs[func.0 as usize];
        if given != info.params as usize {
            return Err(Error::at(
                name_tok.start,
                format!(
                    "'{}' takes {}, but {} given",
                    info.name,
                    plural(info.params as usize, "argument"),
                    match given {
                        1 => "1 was".to_string(),
                        n => format!("{n} were"),
                    },
                ),
            ));
        }
        info.first_call.get_or_insert(name_tok.start);

        let args = ast.add_expr_list(&self.pending_exprs[base..]);
        self.pending_exprs.truncate(base);
        self.node(ast, Expr::Call(func, args), height)
    }

    // Tokens

    /// Goes one nesting level deeper. The caller subtracts from `depth` again
    /// when it is done; after an error nobody looks at `depth` any more.
    fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        self.check_depth(self.depth)
    }

    fn check_depth(&self, depth: u32) -> Result<(), Error> {
        if depth > MAX_DEPTH {
            return Err(Error::at(
                self.tok.start,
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
    fn unexpected(&self, what: &str) -> Error {
        let msg = match self.tok.kind {
            TokenKind::Eof => format!("expected {what}, found end of file"),
            TokenKind::KwOther => format!("'{}' is not supported yet", self.text(self.tok)),
            _ => format!("expected {what}, found '{}'", self.text(self.tok)),
        };
        Error::at(self.tok.start, msg)
    }

    fn text(&self, tok: Token) -> &'a str {
        let bytes = &self.src[tok.start as usize..][..tok.len as usize];
        // The lexer only builds tokens out of ASCII bytes.
        std::str::from_utf8(bytes).expect("token text is ASCII")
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

/// Converts the text of an integer constant such as `42`, `0x2A` or `052` to
/// its value.
///
/// Only constants of type `int` are accepted. One with a suffix, or one too
/// large for `int`, has another type in C, and arithmetic on it would have to
/// be done in that type.
fn int_value(text: &str) -> Result<i32, String> {
    let body = text.trim_end_matches(['u', 'U', 'l', 'L']);
    let suffix = &text[body.len()..];
    let suffix_ok = matches!(
        suffix.to_ascii_lowercase().as_str(),
        "" | "u" | "l" | "ul" | "lu" | "ll" | "ull" | "llu"
    ) && !suffix.contains("lL")
        && !suffix.contains("Ll");
    if !suffix_ok {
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

    if !suffix.is_empty() {
        return Err(format!(
            "integer suffix '{suffix}' is not supported yet: every value is an 'int' for now"
        ));
    }
    i32::try_from(value).map_err(|_| {
        "integer constant does not fit in 'int'; other integer types are not supported yet"
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::int_value;

    #[test]
    fn int_constants() {
        assert_eq!(int_value("0"), Ok(0));
        assert_eq!(int_value("42"), Ok(42));
        assert_eq!(int_value("0x2A"), Ok(42));
        assert_eq!(int_value("0X2a"), Ok(42));
        assert_eq!(int_value("052"), Ok(42));
        assert_eq!(int_value("2147483647"), Ok(i32::MAX));
        assert_eq!(int_value("0x7fffffff"), Ok(i32::MAX));

        // Valid C, but not of type int.
        assert!(int_value("2147483648").is_err());
        assert!(int_value("0xFFFFFFFF").is_err());
        assert!(int_value("42u").is_err());
        assert!(int_value("42ULL").is_err());

        // Not valid C.
        assert!(int_value("18446744073709551616").is_err());
        assert!(int_value("09").is_err());
        assert!(int_value("0x").is_err());
        assert!(int_value("12ab").is_err());
        assert!(int_value("1_000").is_err());
        assert!(int_value("42lL").is_err());
        assert!(int_value("42uu").is_err());
    }
}
