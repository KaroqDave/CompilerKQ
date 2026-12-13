//! Recursive-descent parser. Names and object types are resolved as each
//! function is parsed. Only type layouts, declarations and static data
//! survive between functions.

mod constants;
mod declarations;
mod expressions;

use std::collections::HashMap;

use crate::ast::{
    Ast, BinaryOp, Data, DataRef, Expr, ExprId, FuncId, Function, REGISTER_ARGS, Slot, Stmt,
    StmtId, StmtList, UnaryOp, Width,
};
use crate::diag::Error;
use crate::lexer::{Lexer, Token, TokenKind, decode_literal};
use crate::types::{Field, Kind, Ty, Types};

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
    globals: HashMap<&'a str, (Ty, DataRef)>,
    tags: Vec<(&'a str, Ty)>,
    defining: Vec<Ty>,
    types: Types<'a>,
    data: Data,
    return_ty: Ty,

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
#[derive(Clone, Copy)]
struct ParsedExpr {
    id: ExprId,
    height: u32,
    ty: Ty,
    place: bool,
}

struct FuncInfo<'a> {
    name: &'a str,
    params: Vec<Ty>,
    result: Ty,
    defined: bool,
    /// Position of the first call, for reporting a function that is called
    /// but never defined.
    first_call: Option<u32>,
}

struct Local<'a> {
    name: &'a str,
    slot: Slot,
    ty: Ty,
}

/// What to restore when a scope ends.
struct Scope {
    locals_len: usize,
    tags_len: usize,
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
            globals: HashMap::new(),
            tags: Vec::new(),
            defining: Vec::new(),
            types: Types::new(),
            data: Data::default(),
            return_ty: Ty::INT,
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

    /// All definitions are known now; the writer can lay out static objects.
    pub fn finish(self) -> Result<(FuncId, Data), Error> {
        for info in &self.funcs {
            if let (false, Some(pos)) = (info.defined, info.first_call) {
                return Err(Error::at(
                    pos,
                    format!("function '{}' is declared but never defined", info.name),
                ));
            }
        }
        match self.func_ids.get("main") {
            Some(&id) if self.funcs[id.0 as usize].defined => Ok((id, self.data)),
            _ => Err(Error::global("no 'main' function defined")),
        }
    }

    // Scopes and variables

    fn push_scope(&mut self) {
        self.scopes.push(Scope {
            locals_len: self.locals.len(),
            tags_len: self.tags.len(),
            frame_used: self.frame_used,
        });
    }

    /// Ends the innermost scope. Its variables' slots become free for the
    /// scopes that follow.
    fn pop_scope(&mut self) {
        let scope = self.scopes.pop().expect("a scope is open");
        self.locals.truncate(scope.locals_len);
        self.tags.truncate(scope.tags_len);
        self.frame_used = scope.frame_used;
    }

    fn new_slot(&mut self, ty: Ty, pos: u32) -> Result<Slot, Error> {
        let layout = self.types[ty];
        let size = layout.complete_size(pos)?;
        self.frame_used = (self.frame_used + size).next_multiple_of(layout.align);
        if self.frame_used > MAX_FRAME {
            return Err(Error::at(pos, "function stack frame is too large"));
        }
        self.frame_max = self.frame_max.max(self.frame_used);
        Ok(-(self.frame_used as Slot))
    }

    fn add_local(&mut self, name_tok: Token, slot: Slot, ty: Ty) -> Result<(), Error> {
        let name = self.text(name_tok);
        let scope_start = self.scopes.last().expect("a scope is open").locals_len;
        if self.locals[scope_start..].iter().any(|l| l.name == name) {
            return Err(Error::at(
                name_tok.start,
                format!("redefinition of '{name}'"),
            ));
        }
        self.locals.push(Local { name, slot, ty });
        Ok(())
    }

    fn starts_type(&self) -> bool {
        matches!(
            self.tok.kind,
            TokenKind::KwInt | TokenKind::KwChar | TokenKind::KwStruct
        )
    }

    // Statements

    /// Parses declarations and statements after a `{`, up to and including
    /// the `}`.
    fn block_items(&mut self, ast: &mut Ast) -> Result<StmtList, Error> {
        let base = self.pending_stmts.len();
        while !self.eat(TokenKind::RBrace)? {
            let item = match self.tok.kind {
                TokenKind::Eof => return Err(self.unexpected("'}'")),
                _ if self.starts_type() => self.declaration(ast)?,
                _ => self.stmt(ast)?,
            };
            self.pending_stmts.push(item);
        }
        let list = ast.add_stmt_list(&self.pending_stmts[base..]);
        self.pending_stmts.truncate(base);
        Ok(list)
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
                        "'return' without a value in a non-void function",
                    ));
                }
                let pos = self.tok.start;
                let value = self.expr(ast)?;
                let value = self.convert(ast, self.return_ty, value, pos)?;
                self.expect(TokenKind::Semi, "';'")?;
                Stmt::Return(value.id)
            }
            TokenKind::KwIf => {
                self.bump()?;
                let cond = self.condition(ast)?;
                let then = self.stmt(ast)?;
                let otherwise = match self.eat(TokenKind::KwElse)? {
                    true => Some(self.stmt(ast)?),
                    false => None,
                };
                Stmt::If(cond.id, then, otherwise)
            }
            TokenKind::KwWhile => {
                self.bump()?;
                let cond = self.condition(ast)?;
                let body = self.loop_body(ast)?;
                Stmt::While(cond.id, body)
            }
            TokenKind::KwDo => {
                self.bump()?;
                let body = self.loop_body(ast)?;
                self.expect(TokenKind::KwWhile, "'while'")?;
                let cond = self.condition(ast)?;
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
            _ if self.starts_type() => {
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

        let init = if self.starts_type() {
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
            _ => {
                let pos = self.tok.start;
                let value = self.expr(ast)?;
                self.scalar(value.ty, pos)?;
                Some(value.id)
            }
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

    fn condition(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        let value = self.paren_expr(ast)?;
        self.scalar(value.ty, pos)?;
        Ok(value)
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
        return Err(format!("integer suffix '{suffix}' is not supported yet"));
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
