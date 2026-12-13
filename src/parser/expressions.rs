//! Expressions retain their declared type and addressability until an
//! operator applies conversions. In particular &a and a decay differently.

use super::*;

impl Parser<'_> {
    pub(super) fn node(
        &self,
        ast: &mut Ast,
        expr: Expr,
        ty: Ty,
        height: u32,
    ) -> Result<ParsedExpr, Error> {
        self.check_depth(self.depth + height)?;
        let place = matches!(expr, Expr::Local(..) | Expr::Global(..) | Expr::Deref(..));
        Ok(ParsedExpr {
            id: ast.add_expr(expr),
            height,
            ty,
            place,
        })
    }

    fn scalar(&self, ty: Ty, pos: u32) -> Result<(), Error> {
        if ty == Ty::VOID || matches!(self.types[ty].kind, Kind::Struct(_)) {
            return Err(Error::at(pos, "expected an integer or pointer"));
        }
        Ok(())
    }

    pub(super) fn truth(
        &mut self,
        ast: &mut Ast,
        value: ParsedExpr,
        pos: u32,
    ) -> Result<ParsedExpr, Error> {
        self.scalar(value.ty, pos)?;
        if value.ty.floating() {
            self.cast(ast, Ty::BOOL, value)
        } else {
            Ok(value)
        }
    }

    fn pointer_pair(&self, a: Ty, b: Ty) -> bool {
        let (Kind::Pointer(x), Kind::Pointer(y)) = (self.types[a].kind, self.types[b].kind) else {
            return false;
        };
        x == y
            || (x == Ty::VOID && !matches!(self.types[y].kind, Kind::Function(_)))
            || (y == Ty::VOID && !matches!(self.types[x].kind, Kind::Function(_)))
    }

    pub(super) fn convert(
        &mut self,
        ast: &mut Ast,
        ty: Ty,
        value: ParsedExpr,
        pos: u32,
    ) -> Result<ParsedExpr, Error> {
        let source = self.types.decay(value.ty);
        if source == ty
            || (source.arithmetic() && ty.arithmetic())
            || self.pointer_pair(source, ty)
            || ty == Ty::BOOL && matches!(self.types[source].kind, Kind::Pointer(_))
            || matches!(self.types[ty].kind, Kind::Pointer(_)) && value.is_null(ast)
        {
            return self.cast(ast, ty, value);
        }
        Err(Error::at(pos, "incompatible types in conversion"))
    }

    // A cast between types with the same representation changes the type
    // and removes addressability but needs no instructions.
    fn cast(&mut self, ast: &mut Ast, ty: Ty, value: ParsedExpr) -> Result<ParsedExpr, Error> {
        let source = self.types.decay(value.ty);
        let from = match value.bitfield(ast) {
            Some(field) if field.bits <= 32 && self.types[source].size == 8 => {
                if field.signed {
                    Width::Int
                } else {
                    Width::UInt
                }
            }
            _ => self.types[source].width(),
        };
        let to = self.types[ty].width();
        if from == to || ty == Ty::VOID {
            return Ok(ParsedExpr {
                ty,
                place: false,
                ..value
            });
        }
        self.node(ast, Expr::Cast(value.id, from, to), ty, value.height + 1)
    }

    pub(super) fn expr(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let mut left = self.assignment(ast)?;
        while self.eat(TokenKind::Comma)? {
            let right = self.assignment(ast)?;
            let ty = self.types.decay(right.ty);
            left = self.node(
                ast,
                Expr::Comma(left.id, right.id),
                ty,
                1 + left.height.max(right.height),
            )?;
        }
        Ok(left)
    }

    pub(super) fn assignment(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        self.enter()?;
        let mut left = self.conditional(ast)?;
        if let Some(op) = assign_op(self.tok.kind) {
            let pos = self.tok.start;
            if !left.place || matches!(self.types[left.ty].kind, Kind::Array(..)) {
                return Err(Error::at(
                    pos,
                    "the left side of an assignment must be a variable",
                ));
            }
            self.bump()?;
            let mut right = self.assignment(ast)?;
            let expr = if let Some(op) = op {
                let (op, common) = match self.types[left.ty].kind {
                    Kind::Pointer(element) if right.ty.integer() => {
                        let stride = self.types[element].complete_size(pos)?;
                        let op = match op {
                            BinaryOp::Add => BinaryOp::PtrAdd(stride),
                            BinaryOp::Sub => BinaryOp::PtrSub(stride),
                            _ => {
                                return Err(Error::at(
                                    pos,
                                    "invalid compound assignment to pointer",
                                ));
                            }
                        };
                        right = self.cast(ast, Ty::LONG, right)?;
                        (op, left.ty)
                    }
                    _ if left.ty.arithmetic() && right.ty.arithmetic() => {
                        let common = self.arithmetic_type(op, left, right, ast, pos)?;
                        right = self.cast(ast, common, right)?;
                        (op, common)
                    }
                    _ => return Err(Error::at(pos, "invalid operands for compound assignment")),
                };
                Expr::AssignOp(op, left.id, right.id, self.types[common].width())
            } else {
                right = self.convert(ast, left.ty, right, pos)?;
                Expr::Assign(left.id, right.id)
            };
            left = self.node(ast, expr, left.ty, 1 + left.height.max(right.height))?;
        }
        self.depth -= 1;
        Ok(left)
    }

    fn conditional(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let cond = self.binary(ast, 1)?;
        let pos = self.tok.start;
        if !self.eat(TokenKind::Question)? {
            return Ok(cond);
        }
        let cond = self.truth(ast, cond, pos)?;
        let then = self.expr(ast)?;
        self.expect(TokenKind::Colon, "':'")?;
        self.enter()?;
        let other = self.conditional(ast)?;
        self.depth -= 1;
        let a = self.types.decay(then.ty);
        let b = self.types.decay(other.ty);
        let ty = if a.arithmetic() && b.arithmetic() {
            then.promoted(ast).usual(other.promoted(ast))
        } else if a == b || matches!(self.types[a].kind, Kind::Pointer(_)) && other.is_null(ast) {
            a
        } else if matches!(self.types[b].kind, Kind::Pointer(_)) && then.is_null(ast) {
            b
        } else if self.pointer_pair(a, b) {
            self.types.pointer(Ty::VOID)
        } else {
            return Err(Error::at(pos, "incompatible conditional operands"));
        };
        let then = self.cast(ast, ty, then)?;
        let other = self.cast(ast, ty, other)?;
        self.node(
            ast,
            Expr::Conditional(cond.id, then.id, other.id),
            ty,
            1 + cond.height.max(then.height).max(other.height),
        )
    }

    fn binary(&mut self, ast: &mut Ast, min_prec: u8) -> Result<ParsedExpr, Error> {
        let mut left = self.unary(ast)?;
        while let Some((op, prec)) = infix_op(self.tok.kind) {
            if prec < min_prec {
                break;
            }
            self.enter()?;
            let pos = self.bump()?.start;
            let right = self.binary(ast, prec + 1)?;
            self.depth -= 1;
            left = match op {
                Infix::Op(op) => self.operation(ast, op, left, right, pos)?,
                Infix::LogicalAnd | Infix::LogicalOr => {
                    let a = self.truth(ast, left, pos)?;
                    let b = self.truth(ast, right, pos)?;
                    let expr = match op {
                        Infix::LogicalAnd => Expr::LogicalAnd(a.id, b.id),
                        _ => Expr::LogicalOr(a.id, b.id),
                    };
                    self.node(ast, expr, Ty::INT, 1 + a.height.max(b.height))?
                }
            };
        }
        Ok(left)
    }

    fn arithmetic_type(
        &self,
        op: BinaryOp,
        left: ParsedExpr,
        right: ParsedExpr,
        ast: &Ast,
        pos: u32,
    ) -> Result<Ty, Error> {
        use BinaryOp::*;
        if matches!(op, Rem | Shl | Shr | BitAnd | BitOr | BitXor)
            && (left.ty.floating() || right.ty.floating())
        {
            return Err(Error::at(pos, "operator requires integer operands"));
        }
        let ty = left.promoted(ast);
        Ok(if matches!(op, Shl | Shr) {
            ty
        } else {
            ty.usual(right.promoted(ast))
        })
    }

    fn operation(
        &mut self,
        ast: &mut Ast,
        op: BinaryOp,
        mut left: ParsedExpr,
        mut right: ParsedExpr,
        pos: u32,
    ) -> Result<ParsedExpr, Error> {
        use BinaryOp::*;
        left.ty = self.types.decay(left.ty);
        right.ty = self.types.decay(right.ty);
        if op == Add && left.ty.integer() && matches!(self.types[right.ty].kind, Kind::Pointer(_)) {
            std::mem::swap(&mut left, &mut right);
        }
        let invalid = || Error::at(pos, "invalid operands for binary operator");
        let (op, result, width) = match (self.types[left.ty].kind, self.types[right.ty].kind) {
            _ if left.ty.arithmetic() && right.ty.arithmetic() => {
                let ty = self.arithmetic_type(op, left, right, ast, pos)?;
                left = self.cast(ast, ty, left)?;
                right = self.cast(ast, ty, right)?;
                (
                    op,
                    if matches!(op, Eq | Ne | Lt | Le | Gt | Ge) {
                        Ty::INT
                    } else {
                        ty
                    },
                    self.types[ty].width(),
                )
            }
            (Kind::Pointer(target), _) if right.ty.integer() && matches!(op, Add | Sub) => {
                let stride = self.types[target].complete_size(pos)?;
                right = self.cast(ast, Ty::LONG, right)?;
                (
                    if op == Add {
                        PtrAdd(stride)
                    } else {
                        PtrSub(stride)
                    },
                    left.ty,
                    Width::Pointer,
                )
            }
            (Kind::Pointer(target), Kind::Pointer(_))
                if left.ty == right.ty && !matches!(self.types[target].kind, Kind::Function(_)) =>
            {
                let op = match op {
                    Sub => PtrDiff(self.types[target].complete_size(pos)?),
                    Eq => PtrEq,
                    Ne => PtrNe,
                    Lt => PtrLt,
                    Le => PtrLe,
                    Gt => PtrGt,
                    Ge => PtrGe,
                    _ => return Err(invalid()),
                };
                (
                    op,
                    if matches!(op, PtrDiff(_)) {
                        Ty::LONG
                    } else {
                        Ty::INT
                    },
                    Width::Pointer,
                )
            }
            _ if matches!(op, Eq | Ne)
                && (self.pointer_pair(left.ty, right.ty)
                    || matches!(self.types[left.ty].kind, Kind::Pointer(_))
                        && right.is_null(ast)
                    || matches!(self.types[right.ty].kind, Kind::Pointer(_))
                        && left.is_null(ast)) =>
            {
                (
                    if op == Eq { PtrEq } else { PtrNe },
                    Ty::INT,
                    Width::Pointer,
                )
            }
            _ => return Err(invalid()),
        };
        self.node(
            ast,
            Expr::Binary(op, left.id, right.id, width),
            result,
            1 + left.height.max(right.height),
        )
    }

    fn parenthesized_type(&self) -> Result<bool, Error> {
        Ok(self.tok.kind == TokenKind::LParen
            && self.is_type_token(self.lexer.clone().next_token()?))
    }

    fn unary(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        if self.parenthesized_type()? {
            self.enter()?;
            let pos = self.bump()?.start;
            let ty = self.type_name(ast)?;
            self.expect(RParen, "')'")?;
            if self.tok.kind == LBrace {
                let value = self.compound_literal(ast, ty, pos)?;
                self.depth -= 1;
                return self.postfix(ast, value);
            }
            let arg = self.unary(ast)?;
            self.depth -= 1;
            let src = self.types.decay(arg.ty);
            let ptr = |ty| matches!(self.types[ty].kind, Kind::Pointer(_));
            if ty != Ty::VOID
                && !(ty.arithmetic() && src.arithmetic()
                    || ptr(ty) && (src.integer() || ptr(src))
                    || ty.integer() && ptr(src))
            {
                return Err(Error::at(pos, "invalid cast"));
            }
            return self.cast(ast, ty, arg);
        }
        if !matches!(
            self.tok.kind,
            Plus | Minus | Bang | Tilde | Star | Amp | PlusPlus | MinusMinus | KwSizeof | KwAlignof
        ) {
            let value = self.primary(ast)?;
            return self.postfix(ast, value);
        }
        let tok = self.bump()?;
        self.enter()?;
        if matches!(tok.kind, KwSizeof | KwAlignof) {
            let ty = if self.parenthesized_type()? {
                self.bump()?;
                let ty = self.type_name(ast)?;
                self.expect(RParen, "')'")?;
                if tok.kind == KwSizeof && self.tok.kind == LBrace {
                    let value = self.compound_literal(ast, ty, tok.start)?;
                    self.postfix(ast, value)?.ty
                } else {
                    ty
                }
            } else {
                if tok.kind == KwAlignof {
                    return Err(self.unexpected("a parenthesized type"));
                }
                let v = self.unary(ast)?;
                if v.bitfield(ast).is_some() {
                    return Err(Error::at(tok.start, "sizeof applied to a bit-field"));
                }
                v.ty
            };
            self.depth -= 1;
            let layout = self.types[ty];
            let size = layout.complete_size(tok.start)?;
            let n = if tok.kind == KwSizeof {
                size
            } else {
                layout.align
            };
            return self.node(ast, Expr::Number(u64::from(n), Width::ULong), Ty::ULONG, 0);
        }
        let operand = self.unary(ast)?;
        self.depth -= 1;
        let op = match tok.kind {
            Amp => {
                let ty = self.types.pointer(operand.ty);
                if matches!(self.types[operand.ty].kind, Kind::Function(_)) {
                    return Ok(ParsedExpr { ty, ..operand });
                }
                if !operand.place || operand.bitfield(ast).is_some() {
                    return Err(Error::at(
                        tok.start,
                        "cannot take the address of this expression",
                    ));
                }
                return self.node(ast, Expr::Address(operand.id), ty, 1 + operand.height);
            }
            Star => return self.deref(ast, operand, tok.start),
            PlusPlus | MinusMinus => return self.increment(ast, operand, tok, false),
            Bang => {
                let v = self.truth(ast, operand, tok.start)?;
                return self.node(
                    ast,
                    Expr::Unary(UnaryOp::LogicalNot, v.id, self.types[v.ty].width()),
                    Ty::INT,
                    v.height + 1,
                );
            }
            _ if !operand.ty.arithmetic() || tok.kind == Tilde && !operand.ty.integer() => {
                return Err(Error::at(tok.start, "unary operator requires an integer"));
            }
            Plus => UnaryOp::Plus,
            Minus => UnaryOp::Negate,
            Tilde => UnaryOp::BitNot,
            _ => unreachable!(),
        };
        let ty = operand.promoted(ast);
        let operand = self.cast(ast, ty, operand)?;
        if let (UnaryOp::Negate, Expr::Int(value)) = (op, ast.expr(operand.id)) {
            return self.node(ast, Expr::Int(value.wrapping_neg()), Ty::INT, 0);
        }
        self.node(
            ast,
            Expr::Unary(op, operand.id, self.types[ty].width()),
            ty,
            1 + operand.height,
        )
    }

    fn deref(&mut self, ast: &mut Ast, pointer: ParsedExpr, pos: u32) -> Result<ParsedExpr, Error> {
        let ty = self.types.decay(pointer.ty);
        let Kind::Pointer(element) = self.types[ty].kind else {
            return Err(Error::at(pos, "cannot dereference a non-pointer"));
        };
        if matches!(self.types[element].kind, Kind::Function(_)) {
            return Ok(ParsedExpr {
                ty: element,
                place: false,
                ..pointer
            });
        }
        self.types[element].complete_size(pos)?;
        self.node(
            ast,
            Expr::Deref(pointer.id, self.types[element].width()),
            element,
            pointer.height + 1,
        )
    }

    fn postfix(&mut self, ast: &mut Ast, mut value: ParsedExpr) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        loop {
            let tok = self.tok;
            match tok.kind {
                PlusPlus | MinusMinus => {
                    self.bump()?;
                    value = self.increment(ast, value, tok, true)?;
                }
                LParen => value = self.call(ast, value, tok)?,
                LBracket => {
                    self.bump()?;
                    let index = self.expr(ast)?;
                    self.expect(RBracket, "']'")?;
                    let address = self.operation(ast, BinaryOp::Add, value, index, tok.start)?;
                    value = self.deref(ast, address, tok.start)?;
                }
                Dot | Arrow => {
                    self.bump()?;
                    let member = self.expect(Ident, "a member name")?;
                    if tok.kind == Arrow {
                        value = self.deref(ast, value, tok.start)?;
                    }
                    let field = self
                        .types
                        .field(value.ty, self.text(member), member.start)?;
                    let mut address = value.id;
                    let mut height = value.height;
                    if field.offset != 0 {
                        let offset = ast.add_expr(Expr::Int(field.offset as i32));
                        address = ast.add_expr(Expr::Binary(
                            BinaryOp::PtrAdd(1),
                            address,
                            offset,
                            Width::Pointer,
                        ));
                        height += 1;
                    }
                    let place = value.place;
                    value = self.node(
                        ast,
                        Expr::Deref(address, field.width(&self.types)),
                        field.ty,
                        height + 1,
                    )?;
                    value.place = place;
                }
                _ => return Ok(value),
            }
        }
    }

    fn increment(
        &self,
        ast: &mut Ast,
        operand: ParsedExpr,
        op: Token,
        postfix: bool,
    ) -> Result<ParsedExpr, Error> {
        if !operand.place
            || !(operand.ty.arithmetic() || matches!(self.types[operand.ty].kind, Kind::Pointer(_)))
        {
            return Err(Error::at(
                op.start,
                format!("the operand of '{}' must be a variable", self.text(op)),
            ));
        }
        let step = match self.types[operand.ty].kind {
            Kind::Pointer(element) => self.types[element].complete_size(op.start)? as i32,
            _ => 1,
        };
        let delta = if op.kind == TokenKind::PlusPlus {
            step
        } else {
            -step
        };
        self.node(
            ast,
            Expr::Increment {
                target: operand.id,
                delta,
                postfix,
            },
            operand.ty,
            operand.height + 1,
        )
    }

    fn primary(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let tok = self.tok;
        match tok.kind {
            TokenKind::Number => {
                self.bump()?;
                let (expr, ty) =
                    numbers::literal(self.text(tok)).map_err(|msg| Error::at(tok.start, msg))?;
                self.node(ast, expr, ty, 0)
            }
            TokenKind::CharLiteral => {
                self.bump()?;
                let mut value = 0;
                decode_literal(self.src, tok, |byte| value = byte as i8 as i32)?;
                self.node(ast, Expr::Int(value), Ty::INT, 0)
            }
            TokenKind::StringLiteral => {
                let (data, len) = self.string(0)?;
                let ty = self.types.array(Ty::CHAR, len, tok.start)?;
                self.node(ast, Expr::Global(data, Width::Block(len)), ty, 0)
            }
            TokenKind::LParen => self.paren_expr(ast),
            TokenKind::KwGeneric => self.generic(ast),
            TokenKind::Ident => {
                self.bump()?;
                let name = self.text(tok);
                let is_call = self.tok.kind == TokenKind::LParen;
                if is_call && name == "__builtin_offsetof" {
                    return self.offsetof(ast, tok.start);
                }
                if is_call
                    && matches!(
                        name,
                        "__builtin_va_start"
                            | "__builtin_va_arg"
                            | "__builtin_va_copy"
                            | "__builtin_va_end"
                    )
                {
                    return self.va_builtin(ast, tok);
                }
                if let Some(n) = self.enumerator(name) {
                    return self.node(ast, Expr::Int(n), Ty::INT, 0);
                }
                let object = if let Some(local) = self.locals.iter().rev().find(|l| l.name == name)
                {
                    let width = self.types[local.ty].width();
                    let expr = match local.data {
                        Some(data) => Expr::Global(data, width),
                        None => Expr::Local(local.slot, width),
                    };
                    Some((local.ty, expr))
                } else {
                    self.globals
                        .get(name)
                        .map(|&(ty, data)| (ty, Expr::Global(data, self.types[ty].width())))
                };
                let value = if let Some((ty, expr)) = object {
                    self.node(ast, expr, ty, 0)?
                } else if let Some(&func) = self.func_ids.get(name) {
                    let info = &mut self.funcs[func.0 as usize];
                    info.called = true;
                    let ty = info.ty;
                    self.node(ast, Expr::Function(func), ty, 0)?
                } else if is_call {
                    return Err(Error::at(
                        tok.start,
                        format!("call to undeclared function '{name}'"),
                    ));
                } else {
                    return Err(Error::at(
                        tok.start,
                        format!("use of undeclared variable '{name}'"),
                    ));
                };
                if is_call {
                    self.call(ast, value, tok)
                } else {
                    Ok(value)
                }
            }
            _ => Err(self.unexpected("an expression")),
        }
    }

    fn call(
        &mut self,
        ast: &mut Ast,
        callee: ParsedExpr,
        token: Token,
    ) -> Result<ParsedExpr, Error> {
        let name = if token.kind == TokenKind::Ident {
            self.text(token)
        } else {
            "function pointer"
        };
        let ty = match self.types[callee.ty].kind {
            Kind::Pointer(target) => target,
            _ => callee.ty,
        };
        if !matches!(self.types[ty].kind, Kind::Function(_)) {
            return Err(Error::at(
                token.start,
                format!("'{name}' is a variable, not a function"),
            ));
        }
        self.bump()?;
        let base = self.pending_exprs.len();
        let mut height = callee.height + 1;
        let sig = self.types.signature(ty);
        let (required, result, variadic) = (sig.params.len(), sig.result, sig.variadic);
        if !self.eat(TokenKind::RParen)? {
            loop {
                let pos = self.tok.start;
                let mut arg = self.assignment(ast)?;
                let n = self.pending_exprs.len() - base;
                if let Some(&param) = self.types.signature(ty).params.get(n) {
                    arg = self.convert(ast, param, arg, pos)?;
                } else if variadic {
                    self.scalar(arg.ty, pos)?;
                    let promoted = if arg.ty == Ty::FLOAT {
                        Ty::DOUBLE
                    } else if arg.ty.integer() {
                        arg.promoted(ast)
                    } else {
                        self.types.decay(arg.ty)
                    };
                    arg = self.cast(ast, promoted, arg)?;
                }
                height = height.max(1 + arg.height);
                self.pending_exprs
                    .push((arg.id, self.types[arg.ty].width()));
                if !self.eat(TokenKind::Comma)? {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "')'")?;
        }
        let given = self.pending_exprs.len() - base;
        if given < required || (!variadic && given > required) {
            return Err(Error::at(
                token.start,
                format!(
                    "'{}' takes {}, but {} given",
                    name,
                    plural(required, "argument"),
                    if given == 1 {
                        "1 was".to_string()
                    } else {
                        format!("{given} were")
                    }
                ),
            ));
        }
        let args = ast.add_expr_list(&self.pending_exprs[base..]);
        self.pending_exprs.truncate(base);
        self.node(
            ast,
            Expr::Call(callee.id, args, self.types[result].width(), variadic),
            result,
            height,
        )
    }
}

impl ParsedExpr {
    fn is_null(self, ast: &Ast) -> bool {
        self.ty.integer() && constants::integer(ast, self.id) == Some(0)
    }

    fn bitfield(self, ast: &Ast) -> Option<crate::ast::BitField> {
        match ast.expr(self.id) {
            Expr::Deref(_, Width::Bits(bits)) => Some(bits),
            _ => None,
        }
    }

    fn promoted(self, ast: &Ast) -> Ty {
        if let Some(field) = self.bitfield(ast) {
            if field.bits < 32 || field.bits == 32 && field.signed {
                return Ty::INT;
            }
            if field.bits == 32 {
                return Ty::UINT;
            }
        }
        self.ty.promote()
    }
}
