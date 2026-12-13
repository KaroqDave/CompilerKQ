//! Expressions retain their declared type and addressability until an
//! operator applies conversions. In particular &a and a decay differently.

use super::*;

impl Parser<'_> {
    fn node(&self, ast: &mut Ast, expr: Expr, ty: Ty, height: u32) -> Result<ParsedExpr, Error> {
        self.check_depth(self.depth + height)?;
        let place = matches!(expr, Expr::Local(..) | Expr::Global(..) | Expr::Deref(..));
        Ok(ParsedExpr {
            id: ast.add_expr(expr),
            height,
            ty,
            place,
        })
    }

    pub(super) fn scalar(&self, ty: Ty, pos: u32) -> Result<(), Error> {
        if matches!(self.types[ty].kind, Kind::Struct(_)) {
            return Err(Error::at(pos, "expected an integer or pointer"));
        }
        Ok(())
    }

    pub(super) fn convert(
        &mut self,
        ast: &mut Ast,
        ty: Ty,
        value: ParsedExpr,
        pos: u32,
    ) -> Result<ParsedExpr, Error> {
        let source = self.types.decay(value.ty);
        if ty == Ty::CHAR && source == Ty::INT {
            return self.node(ast, Expr::Narrow(value.id), ty, value.height + 1);
        }
        if source == ty
            || (source.integer() && ty.integer())
            || (matches!(self.types[ty].kind, Kind::Pointer(_)) && value.is_null(ast))
        {
            return Ok(ParsedExpr {
                ty,
                place: false,
                ..value
            });
        }
        Err(Error::at(pos, "incompatible types in conversion"))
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
            let right = self.assignment(ast)?;
            let right = if op.is_none() {
                self.convert(ast, left.ty, right, pos)?
            } else {
                right
            };
            let height = 1 + left.height.max(right.height);
            let expr = if let Some(op) = op {
                let op = match self.types[left.ty].kind {
                    Kind::Pointer(element) if right.ty.integer() => match op {
                        BinaryOp::Add => BinaryOp::PtrAdd(self.types[element].complete_size(pos)?),
                        BinaryOp::Sub => BinaryOp::PtrSub(self.types[element].complete_size(pos)?),
                        _ => return Err(Error::at(pos, "invalid compound assignment to pointer")),
                    },
                    _ if left.ty.integer() && right.ty.integer() => op,
                    _ => return Err(Error::at(pos, "invalid operands for compound assignment")),
                };
                Expr::AssignOp(op, left.id, right.id)
            } else {
                Expr::Assign(left.id, right.id)
            };
            left = self.node(ast, expr, left.ty, height)?;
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
        self.scalar(cond.ty, pos)?;
        let then = self.expr(ast)?;
        self.expect(TokenKind::Colon, "':'")?;
        self.enter()?;
        let other = self.conditional(ast)?;
        self.depth -= 1;
        let a = self.types.decay(then.ty);
        let b = self.types.decay(other.ty);
        let ty = if a.integer() && b.integer() {
            Ty::INT
        } else if a == b || (matches!(self.types[a].kind, Kind::Pointer(_)) && other.is_null(ast)) {
            a
        } else if matches!(self.types[b].kind, Kind::Pointer(_)) && then.is_null(ast) {
            b
        } else {
            return Err(Error::at(pos, "incompatible conditional operands"));
        };
        let height = 1 + cond.height.max(then.height).max(other.height);
        self.node(
            ast,
            Expr::Conditional(cond.id, then.id, other.id),
            ty,
            height,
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
                    self.scalar(left.ty, pos)?;
                    self.scalar(right.ty, pos)?;
                    let expr = match op {
                        Infix::LogicalAnd => Expr::LogicalAnd(left.id, right.id),
                        _ => Expr::LogicalOr(left.id, right.id),
                    };
                    self.node(ast, expr, Ty::INT, 1 + left.height.max(right.height))?
                }
            };
        }
        Ok(left)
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
        if op == Add && left.ty.integer() && !right.ty.integer() {
            std::mem::swap(&mut left, &mut right);
        }
        let invalid = || Error::at(pos, "invalid operands for binary operator");
        let (op, result) = match (self.types[left.ty].kind, self.types[right.ty].kind) {
            _ if left.ty.integer() && right.ty.integer() => (op, Ty::INT),
            (Kind::Pointer(target), _) if right.ty.integer() && matches!(op, Add | Sub) => {
                let stride = self.types[target].complete_size(pos)?;
                (
                    if op == Add {
                        PtrAdd(stride)
                    } else {
                        PtrSub(stride)
                    },
                    left.ty,
                )
            }
            (Kind::Pointer(target), Kind::Pointer(_)) if left.ty == right.ty => {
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
                (op, Ty::INT)
            }
            (Kind::Pointer(_), _) if right.is_null(ast) && matches!(op, Eq | Ne) => {
                (if op == Eq { PtrEq } else { PtrNe }, Ty::INT)
            }
            (_, Kind::Pointer(_)) if left.is_null(ast) && matches!(op, Eq | Ne) => {
                (if op == Eq { PtrEq } else { PtrNe }, Ty::INT)
            }
            _ => return Err(invalid()),
        };
        self.node(
            ast,
            Expr::Binary(op, left.id, right.id),
            result,
            1 + left.height.max(right.height),
        )
    }

    fn unary(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        if !matches!(
            self.tok.kind,
            Plus | Minus | Bang | Tilde | Star | Amp | PlusPlus | MinusMinus
        ) {
            return self.postfix(ast);
        }
        let tok = self.bump()?;
        self.enter()?;
        let operand = self.unary(ast)?;
        self.depth -= 1;
        let op = match tok.kind {
            Amp => {
                if !operand.place {
                    return Err(Error::at(
                        tok.start,
                        "cannot take the address of this expression",
                    ));
                }
                let ty = self.types.pointer(operand.ty);
                return self.node(ast, Expr::Address(operand.id), ty, 1 + operand.height);
            }
            Star => return self.deref(ast, operand, tok.start),
            PlusPlus | MinusMinus => return self.increment(ast, operand, tok, false),
            Bang => {
                self.scalar(operand.ty, tok.start)?;
                UnaryOp::LogicalNot
            }
            _ if !operand.ty.integer() => {
                return Err(Error::at(tok.start, "unary operator requires an integer"));
            }
            Plus => UnaryOp::Plus,
            Minus => UnaryOp::Negate,
            Tilde => UnaryOp::BitNot,
            _ => unreachable!(),
        };
        if let (UnaryOp::Negate, Expr::Int(value)) = (op, ast.expr(operand.id)) {
            return self.node(ast, Expr::Int(value.wrapping_neg()), Ty::INT, 0);
        }
        self.node(
            ast,
            Expr::Unary(op, operand.id),
            Ty::INT,
            1 + operand.height,
        )
    }

    fn deref(&mut self, ast: &mut Ast, pointer: ParsedExpr, pos: u32) -> Result<ParsedExpr, Error> {
        let ty = self.types.decay(pointer.ty);
        let Kind::Pointer(element) = self.types[ty].kind else {
            return Err(Error::at(pos, "cannot dereference a non-pointer"));
        };
        self.types[element].complete_size(pos)?;
        self.node(
            ast,
            Expr::Deref(pointer.id, self.types[element].width()),
            element,
            pointer.height + 1,
        )
    }

    fn postfix(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        let mut value = self.primary(ast)?;
        loop {
            let tok = self.tok;
            match tok.kind {
                PlusPlus | MinusMinus => {
                    self.bump()?;
                    value = self.increment(ast, value, tok, true)?;
                }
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
                    // Aggregate values already evaluate to their base address.
                    let mut address = value.id;
                    let mut height = value.height;
                    if field.offset != 0 {
                        let offset = ast.add_expr(Expr::Int(field.offset as i32));
                        address = ast.add_expr(Expr::Binary(BinaryOp::PtrAdd(1), address, offset));
                        height += 1;
                    }
                    let place = value.place;
                    value = self.node(
                        ast,
                        Expr::Deref(address, self.types[field.ty].width()),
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
            || !matches!(
                self.types[operand.ty].kind,
                Kind::Int | Kind::Char | Kind::Pointer(_)
            )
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
            TokenKind::Int | TokenKind::CharLiteral => {
                self.bump()?;
                let n = if tok.kind == TokenKind::Int {
                    int_value(self.text(tok)).map_err(|msg| Error::at(tok.start, msg))?
                } else {
                    let mut value = 0;
                    decode_literal(self.src, tok, |byte| value = byte as i8 as i32)?;
                    value
                };
                self.node(ast, Expr::Int(n), Ty::INT, 0)
            }
            TokenKind::StringLiteral => {
                let (data, len) = self.string(0)?;
                let ty = self.types.array(Ty::CHAR, len, tok.start)?;
                self.node(ast, Expr::Global(data, Width::Block(len)), ty, 0)
            }
            TokenKind::LParen => self.paren_expr(ast),
            TokenKind::Ident => {
                self.bump()?;
                let name = self.text(tok);
                let is_call = self.tok.kind == TokenKind::LParen;
                let object = if let Some(local) = self.locals.iter().rev().find(|l| l.name == name)
                {
                    Some((
                        local.ty,
                        Expr::Local(local.slot, self.types[local.ty].width()),
                    ))
                } else {
                    self.globals
                        .get(name)
                        .map(|&(ty, data)| (ty, Expr::Global(data, self.types[ty].width())))
                };
                if let Some((ty, expr)) = object {
                    if is_call {
                        return Err(Error::at(
                            tok.start,
                            format!("'{name}' is a variable, not a function"),
                        ));
                    }
                    return self.node(ast, expr, ty, 0);
                }
                match (self.func_ids.get(name), is_call) {
                    (Some(&func), true) => self.call(ast, func, tok),
                    (Some(_), false) => Err(Error::at(
                        tok.start,
                        format!(
                            "function '{name}' used as a value; function pointers are not supported yet"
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

    fn call(&mut self, ast: &mut Ast, func: FuncId, name_tok: Token) -> Result<ParsedExpr, Error> {
        self.bump()?;
        let base = self.pending_exprs.len();
        let index = func.0 as usize;
        let mut height = 1;
        if !self.eat(TokenKind::RParen)? {
            loop {
                let pos = self.tok.start;
                let mut arg = self.assignment(ast)?;
                let n = self.pending_exprs.len() - base;
                if let Some(&ty) = self.funcs[index].params.get(n) {
                    arg = self.convert(ast, ty, arg, pos)?;
                } else if self.funcs[index].variadic {
                    self.scalar(arg.ty, pos)?;
                }
                height = height.max(1 + arg.height);
                self.pending_exprs.push(arg.id);
                if !self.eat(TokenKind::Comma)? {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "')'")?;
        }
        let given = self.pending_exprs.len() - base;
        let name = self.text(name_tok);
        let info = &mut self.funcs[index];
        if given < info.params.len() || (!info.variadic && given > info.params.len()) {
            return Err(Error::at(
                name_tok.start,
                format!(
                    "'{}' takes {}, but {} given",
                    name,
                    plural(info.params.len(), "argument"),
                    if given == 1 {
                        "1 was".to_string()
                    } else {
                        format!("{given} were")
                    }
                ),
            ));
        }
        info.called = true;
        let ty = info.result;
        let variadic = info.variadic;
        let args = ast.add_expr_list(&self.pending_exprs[base..]);
        self.pending_exprs.truncate(base);
        self.node(
            ast,
            Expr::Call(func, args, self.types[ty].width(), variadic),
            ty,
            height,
        )
    }
}

impl ParsedExpr {
    fn is_null(self, ast: &Ast) -> bool {
        self.ty.integer() && constants::integer(ast, self.id) == Some(0)
    }
}
