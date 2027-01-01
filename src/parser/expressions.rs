//! Expressions retain their declared type and addressability until an
//! operator applies conversions. In particular &a and a decay differently.

use super::*;

impl Parser<'_, '_> {
    #[inline(always)]
    pub(super) fn node(
        &self,
        ast: &mut Ast,
        expr: Expr,
        ty: Ty,
        height: u16,
    ) -> Result<ParsedExpr, Error> {
        debug_assert_eq!(ty, ty.unqualified());
        self.qualified_node(ast, expr, ty, Quals::NONE, height)
    }

    // An object keeps the qualifiers it was declared with, until its value
    // is used (C11 6.3.2.1).
    pub(super) fn object_node(
        &self,
        ast: &mut Ast,
        expr: Expr,
        ty: Ty,
        height: u16,
    ) -> Result<ParsedExpr, Error> {
        self.qualified_node(ast, expr, ty.unqualified(), ty.quals(), height)
    }

    // Most expressions end here. A call from each binary operator was
    // measurably slower.
    #[inline(always)]
    fn qualified_node(
        &self,
        ast: &mut Ast,
        expr: Expr,
        ty: Ty,
        quals: Quals,
        height: u16,
    ) -> Result<ParsedExpr, Error> {
        Self::check_depth(self.depth + u32::from(height), self.tok.start)?;
        let place = matches!(expr, Expr::Local(..) | Expr::Global(..) | Expr::Deref(..));
        let form = if place { Form::PLACE } else { Form::VALUE };
        Ok(ParsedExpr {
            id: ast.add_expr(expr),
            ty,
            height,
            form: form.with(quals),
            bitfield: None,
        })
    }

    // C11 6.3.2.1: const objects and records with a const member are not
    // modifiable. gcc also rejects this in an operand of sizeof.
    fn modifiable(&self, target: ParsedExpr, pos: u32) -> Result<(), Error> {
        if target.form.quals().contains(Quals::CONST) {
            return Err(Error::at(pos, "cannot modify a const object"));
        }
        if matches!(self.types[target.ty].kind, Kind::Struct(_)) && self.types.read_only(target.ty)
        {
            return Err(Error::at(
                pos,
                "cannot assign to a record with a const member",
            ));
        }
        Ok(())
    }

    fn scalar(&self, ty: Ty, pos: u32) -> Result<(), Error> {
        let plain = self.types.plain(ty);
        if ty == Ty::VOID || matches!(self.types[plain].kind, Kind::Struct(_)) {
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
        if self.types.plain(value.ty).floating() {
            self.cast(ast, Ty::BOOL, value)
        } else {
            Ok(value)
        }
    }

    fn pointer_pair(&self, a: Ty, b: Ty) -> bool {
        let (Kind::Pointer(x), Kind::Pointer(y)) = (self.types[a].kind, self.types[b].kind) else {
            return false;
        };
        // A difference in qualifiers deserves a warning but no error.
        x.unqualified() == Ty::VOID || y.unqualified() == Ty::VOID || self.types.similar(x, y)
    }

    pub(super) fn convert(
        &mut self,
        ast: &mut Ast,
        ty: Ty,
        value: ParsedExpr,
        pos: u32,
    ) -> Result<ParsedExpr, Error> {
        let ty = self.types.plain(ty);
        let source = self.types.decay(value.ty);
        if source == ty
            || (source.arithmetic() && ty.arithmetic())
            || self.pointer_pair(source, ty)
            || ty == Ty::BOOL && matches!(self.types[source].kind, Kind::Pointer(_))
            || matches!(self.types[ty].kind, Kind::Pointer(_)) && value.is_null(ast)
        {
            return self.cast(ast, ty, value);
        }
        if let (Kind::Pointer(from), Kind::Pointer(to)) =
            (self.types[source].kind, self.types[ty].kind)
        {
            if from.sign_differs(to) {
                self.lint_signedness(source, ty, pos);
                return self.cast(ast, ty, value);
            }
        }
        Err(self.incompatible(value.ty, ty, pos))
    }

    #[cold]
    fn incompatible(&self, from: Ty, to: Ty, pos: u32) -> Error {
        let (from, to) = (self.describe(from), self.describe(to));
        let msg = format!("incompatible types in conversion from '{from}' to '{to}'");
        Error::at(pos, msg).until(self.tok.start)
    }

    // A cast between types with the same representation changes the type
    // and removes addressability but needs no instructions.
    pub(super) fn cast(
        &mut self,
        ast: &mut Ast,
        ty: Ty,
        value: ParsedExpr,
    ) -> Result<ParsedExpr, Error> {
        let source = self.types.decay(value.ty);
        let from = value.bitfield.map_or_else(
            || self.types[source].width(),
            |field| Width::Bits(field).scalar(),
        );
        let to = self.types[ty].width();
        if from == to || ty == Ty::VOID {
            return Ok(ParsedExpr {
                ty,
                form: Form::VALUE,
                bitfield: None,
                ..value
            });
        }
        self.node(ast, Expr::Cast(value.id, from, to), ty, value.height + 1)
    }

    // Extended integer types retain their precision after promotion. Use
    // the same truncation as a field store, without accessing any storage.
    #[inline]
    fn field_result(
        &self,
        ast: &mut Ast,
        mut value: ParsedExpr,
        field: Option<BitField>,
    ) -> Result<ParsedExpr, Error> {
        if let Some(bits) = field {
            let from = self.types[value.ty].width();
            value = self.node(
                ast,
                Expr::Cast(value.id, from, Width::Bits(bits)),
                value.ty,
                value.height + 1,
            )?;
            value.bitfield = field;
        }
        Ok(value)
    }

    fn arithmetic_operand(
        &mut self,
        ast: &mut Ast,
        ty: Ty,
        field: Option<BitField>,
        value: ParsedExpr,
    ) -> Result<ParsedExpr, Error> {
        // Only conversion of a negative signed operand to an unsigned
        // extended type can change its value after widening to 64 bits.
        let truncate = field.is_some_and(|f| !f.signed) && !value.ty.unsigned();
        let value = self.cast(ast, ty, value)?;
        if truncate {
            self.field_result(ast, value, field)
        } else {
            Ok(value)
        }
    }

    pub(super) fn expr(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let mut left = self.assignment(ast)?;
        while self.tok.kind == TokenKind::Comma {
            let comma = self.bump()?.start;
            if self.lints.is_some() {
                self.lint_comma(ast, left, comma);
            }
            let right = self.assignment(ast)?;
            if let Some(lints) = &mut self.lints {
                // gcc does not look for an assignment behind a comma.
                lints.last_assignment = None;
            }
            let ty = self.types.decay(right.ty);
            left = self.node(
                ast,
                Expr::Comma(left.id, right.id),
                ty,
                1 + left.height.max(right.height),
            )?;
            left.bitfield = right.bitfield;
        }
        Ok(left)
    }

    pub(super) fn assignment(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        self.enter()?;
        let left = self.conditional(ast)?;
        let value = match assign_op(self.tok.kind) {
            Some(op) => self.assign(ast, left, op)?,
            None => left,
        };
        self.depth -= 1;
        Ok(value)
    }

    fn assign(
        &mut self,
        ast: &mut Ast,
        mut left: ParsedExpr,
        op: Option<BinaryOp>,
    ) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        if !left.place() || matches!(self.types[left.ty].kind, Kind::Array(..) | Kind::Vla(..)) {
            return Err(Error::at(
                pos,
                "the left side of an assignment must be a variable",
            ));
        }
        self.modifiable(left, pos)?;
        self.bump()?;
        if self.lints.is_some() && op.is_none() {
            self.lint_target(left.id);
        }
        let mut right = self.assignment(ast)?;
        right.ty = self.types.decay(right.ty);
        if matches!(self.types[left.ty].kind, Kind::Atomic(..)) {
            let value = self.atomic_assignment(ast, left, op, right, pos)?;
            if self.lints.is_some() && op.is_none() {
                self.lint_assignment(value.id);
            }
            return Ok(value);
        }
        let expr = if let Some(op) = op {
            let (op, common) = match self.types[left.ty].kind {
                Kind::Pointer(element) if right.ty.integer() => {
                    let stride = self.pointer_offset(ast, element, &mut right, pos)?;
                    let op = match op {
                        BinaryOp::Add => BinaryOp::PtrAdd(stride),
                        BinaryOp::Sub => BinaryOp::PtrSub(stride),
                        _ => {
                            return Err(Error::at(pos, "invalid compound assignment to pointer"));
                        }
                    };
                    (op, Width::Pointer)
                }
                _ if left.ty.arithmetic() && right.ty.arithmetic() => {
                    let (ty, field) = self.arithmetic_type(op, left, right, pos)?;
                    right = self.arithmetic_operand(ast, ty, field, right)?;
                    (op, field.map_or(self.types[ty].width(), Width::Bits))
                }
                _ => return Err(Error::at(pos, "invalid operands for compound assignment")),
            };
            Expr::AssignOp(op, left.id, right.id, common)
        } else {
            right = self.convert(ast, left.ty, right, pos)?;
            Expr::Assign(left.id, right.id, self.types[left.ty].width())
        };
        let field = left.bitfield;
        left = self.node(ast, expr, left.ty, 1 + left.height.max(right.height))?;
        left.bitfield = field;
        if self.lints.is_some() && op.is_none() {
            self.lint_assignment(left.id);
        }
        Ok(left)
    }

    fn conditional(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let cond = self.binary(ast, 1)?;
        if self.tok.kind != TokenKind::Question {
            return Ok(cond);
        }
        self.arms(ast, cond)
    }

    /// The rest of a conditional expression.
    #[inline(never)]
    fn arms(&mut self, ast: &mut Ast, cond: ParsedExpr) -> Result<ParsedExpr, Error> {
        let pos = self.bump()?.start;
        let (cond, mut then) = if self.tok.kind == TokenKind::Colon {
            // GNU a ?: b tests a before the usual conversions. Save the
            // original value so a call or volatile load happens just once.
            self.scalar(cond.ty, pos)?;
            if constants::integer(ast, cond.id).is_some() {
                (cond, cond)
            } else {
                if self.function_name.is_none() {
                    return Err(Error::at(pos, "expected a constant condition"));
                }
                let ty = self.types.decay(cond.ty);
                let width = self.types[ty].width();
                let slot = self.new_slot(ty, pos)?;
                let mut saved = self.node(ast, Expr::Local(slot, width), ty, 0)?;
                saved.bitfield = cond.bitfield;
                let test = self.node(
                    ast,
                    Expr::Assign(saved.id, cond.id, width),
                    ty,
                    cond.height + 1,
                )?;
                (self.truth(ast, test, pos)?, saved)
            }
        } else {
            (self.truth(ast, cond, pos)?, self.expr(ast)?)
        };
        self.expect(TokenKind::Colon, "':'")?;
        self.enter()?;
        let mut other = self.conditional(ast)?;
        self.depth -= 1;
        let a = self.types.decay(then.ty);
        let b = self.types.decay(other.ty);
        (then.ty, other.ty) = (a, b);
        let (ty, field) = if a.arithmetic() && b.arithmetic() {
            then.usual(other)
        } else if a == b || matches!(self.types[a].kind, Kind::Pointer(_)) && other.is_null(ast) {
            (a, None)
        } else if matches!(self.types[b].kind, Kind::Pointer(_)) && then.is_null(ast) {
            (b, None)
        } else if let (Kind::Pointer(x), Kind::Pointer(y)) =
            (self.types[a].kind, self.types[b].kind)
        {
            // C11 6.5.15: the result has the qualifiers of both targets.
            let target = match self.types.common_target(x, y) {
                Some(target) => target,
                None if self.pointer_pair(a, b) => {
                    let quals = self.types.target_quals(x) | self.types.target_quals(y);
                    Ty::VOID.with(quals)
                }
                None => return Err(Error::at(pos, "incompatible conditional operands")),
            };
            (self.types.pointer(target), None)
        } else {
            return Err(Error::at(pos, "incompatible conditional operands"));
        };
        let then = self.cast(ast, ty, then)?;
        let other = self.cast(ast, ty, other)?;
        if let Some(lints) = &mut self.lints {
            lints.fold(self.tok.start);
        }
        // Both arms determine the type, but a compile-time width check
        // must not introduce a relocation for the unused fallback.
        let result = match constants::integer(ast, cond.id) {
            Some(0) => other,
            Some(_) => then,
            None => self.node(
                ast,
                Expr::Conditional(cond.id, then.id, other.id),
                ty,
                1 + cond.height.max(then.height).max(other.height),
            )?,
        };
        let result = self.field_result(ast, result, field)?;
        if self.lints.is_some() {
            if let Some(n) = constants::integer(ast, cond.id) {
                let unused = if n == 0 { then.id } else { other.id };
                self.lint_dropped(ast, [cond.id, unused], result.id, true);
            }
        }
        Ok(result)
    }

    fn binary(&mut self, ast: &mut Ast, min_prec: u8) -> Result<ParsedExpr, Error> {
        let mut left = self.unary(ast)?;
        while let Some((op, prec)) = infix_op(self.tok.kind) {
            if prec < min_prec {
                break;
            }
            self.enter()?;
            if let Some(lints) = &mut self.lints {
                lints.left_operand(self.tok.start);
            }
            let token = self.bump()?;
            let pos = token.start;
            let right = self.binary(ast, prec + 1)?;
            self.depth -= 1;
            if self.lints.is_some() {
                self.lint_operator(ast, token, right);
            }
            left = match op {
                // Two plain ints require neither promotions nor conversions,
                // and comparisons also have type int. Keep bit-field
                // precision and all other type rules in operation().
                Infix::Op(op)
                    if left.ty == Ty::INT
                        && right.ty == Ty::INT
                        && left.bitfield.is_none()
                        && right.bitfield.is_none() =>
                {
                    self.node(
                        ast,
                        Expr::Binary(op, left.id, right.id, Width::Int),
                        Ty::INT,
                        1 + left.height.max(right.height),
                    )?
                }
                Infix::Op(op) => self.operation(ast, op, left, right, pos)?,
                Infix::LogicalAnd | Infix::LogicalOr => {
                    let a = self.truth(ast, left, pos)?;
                    let b = self.truth(ast, right, pos)?;
                    // Even inside a nonconstant condition the right operand
                    // may refer to a disabled feature with no definition.
                    if let Some(n) = constants::integer(ast, a.id) {
                        if (n == 0) == matches!(op, Infix::LogicalAnd) {
                            if let Some(lints) = &mut self.lints {
                                lints.fold(self.tok.start);
                            }
                            left = self.node(
                                ast,
                                Expr::Number(u64::from(n != 0), Width::Int),
                                Ty::INT,
                                0,
                            )?;
                            if self.lints.is_some() {
                                self.lint_dropped(ast, [a.id, b.id], left.id, false);
                            }
                            continue;
                        }
                    }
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
        pos: u32,
    ) -> Result<(Ty, Option<BitField>), Error> {
        use BinaryOp::*;
        if matches!(op, Rem | Shl | Shr | BitAnd | BitOr | BitXor)
            && (left.ty.floating() || right.ty.floating())
        {
            return Err(Error::at(pos, "operator requires integer operands"));
        }
        Ok(if matches!(op, Shl | Shr) {
            (left.promoted(), left.extended_field())
        } else {
            left.usual(right)
        })
    }

    pub(super) fn pointer_offset(
        &mut self,
        ast: &mut Ast,
        element: Ty,
        offset: &mut ParsedExpr,
        pos: u32,
    ) -> Result<u32, Error> {
        *offset = self.cast(ast, Ty::LONG, *offset)?;
        if element.unqualified() == Ty::VOID {
            return Ok(1);
        }
        if let Kind::Vla(_, slot) = self.types[element].kind {
            let size = ast.add_expr(Expr::Local(slot, Width::Long));
            *offset = self.node(
                ast,
                Expr::Binary(BinaryOp::Mul, offset.id, size, Width::Long),
                Ty::LONG,
                offset.height + 1,
            )?;
            Ok(1)
        } else {
            self.types[element].stride(pos)
        }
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
        if left.ty.arithmetic() && right.ty.arithmetic() {
            // Equal, already promoted integers need no conversions,
            // including for shifts. Bit-fields have their own precision.
            let (ty, field) = if left.ty == right.ty
                && left.ty.integer()
                && left.ty.promote() == left.ty
                && left.bitfield.is_none()
                && right.bitfield.is_none()
            {
                (left.ty, None)
            } else {
                let (ty, field) = self.arithmetic_type(op, left, right, pos)?;
                left = self.arithmetic_operand(ast, ty, field, left)?;
                // Shift counts promote independently. Narrowing a 64-bit
                // count to int here could hide an out-of-range shift.
                right = if matches!(op, Shl | Shr) {
                    self.cast(ast, right.promoted(), right)?
                } else {
                    self.arithmetic_operand(ast, ty, field, right)?
                };
                (ty, field)
            };
            let comparison = matches!(op, Eq | Ne | Lt | Le | Gt | Ge);
            let value = self.node(
                ast,
                Expr::Binary(op, left.id, right.id, self.types[ty].width()),
                if comparison { Ty::INT } else { ty },
                1 + left.height.max(right.height),
            )?;
            return self.field_result(ast, value, if comparison { None } else { field });
        }
        left.ty = self.types.decay(left.ty);
        right.ty = self.types.decay(right.ty);
        if left.ty.arithmetic() && right.ty.arithmetic() {
            // At least one of the operands was an atomic object.
            return self.operation(ast, op, left, right, pos);
        }
        if op == Add && left.ty.integer() && matches!(self.types[right.ty].kind, Kind::Pointer(_)) {
            std::mem::swap(&mut left, &mut right);
        }
        let invalid = || Error::at(pos, "invalid operands for binary operator");
        let (op, result) = match (self.types[left.ty].kind, self.types[right.ty].kind) {
            (Kind::Pointer(target), _) if right.ty.integer() && matches!(op, Add | Sub) => {
                let stride = self.pointer_offset(ast, target, &mut right, pos)?;
                (
                    if op == Add {
                        PtrAdd(stride)
                    } else {
                        PtrSub(stride)
                    },
                    left.ty,
                )
            }
            (Kind::Pointer(target), Kind::Pointer(other))
                if self.types.similar(target, other)
                    && !matches!(self.types[target].kind, Kind::Function(_)) =>
            {
                let op = match op {
                    Sub if self.types.common_target(target, other).is_none() => {
                        return Err(invalid());
                    }
                    Sub if target.unqualified() == Ty::VOID => PtrDiff(1),
                    Sub => {
                        if let Kind::Vla(_, slot) = self.types[target].kind {
                            let bytes = ast.add_expr(Expr::Binary(
                                PtrDiff(1),
                                left.id,
                                right.id,
                                Width::Pointer,
                            ));
                            let size = ast.add_expr(Expr::Local(slot, Width::Long));
                            return self.node(
                                ast,
                                Expr::Binary(Div, bytes, size, Width::Long),
                                Ty::LONG,
                                2 + left.height.max(right.height),
                            );
                        }
                        if !matches!(self.types[other].kind, Kind::Vla(..)) {
                            self.types[other].stride(pos)?;
                        }
                        PtrDiff(self.types[target].stride(pos)?)
                    }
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
                )
            }
            _ if matches!(op, Eq | Ne)
                && (self.pointer_pair(left.ty, right.ty)
                    || matches!(self.types[left.ty].kind, Kind::Pointer(_))
                        && right.is_null(ast)
                    || matches!(self.types[right.ty].kind, Kind::Pointer(_))
                        && left.is_null(ast)) =>
            {
                // Fold both operand orders as pointer comparisons, including
                // a null integer constant on the left of a static initializer.
                if left.ty.integer() {
                    left = self.cast(ast, right.ty, left)?;
                } else if right.ty.integer() {
                    right = self.cast(ast, left.ty, right)?;
                }
                (if op == Eq { PtrEq } else { PtrNe }, Ty::INT)
            }
            _ => return Err(invalid()),
        };
        self.node(
            ast,
            Expr::Binary(op, left.id, right.id, Width::Pointer),
            result,
            1 + left.height.max(right.height),
        )
    }

    fn mark_called(&mut self, id: FuncId) {
        self.funcs[id.0 as usize].called = true;
        if let Some(effects) = &mut self.effects {
            effects.called.push(id);
        }
    }

    // Only after parsing sizeof's operand do we know whether it has
    // VLA type. Keep its temporary slots and references only in that case.
    pub(super) fn maybe_evaluated<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<(T, bool), Error>,
    ) -> Result<T, Error> {
        let outer = std::mem::replace(&mut self.unevaluated, true);
        let calls = self.deferred_calls.len();
        let pending = self.pending_stmts.len();
        let frame = (self.frame_used, self.frame_max);
        let name = self.function_name;
        let bytes = self.data.bytes.len();
        let pointers = self.data.pointers.len();
        let (result, evaluated) = parse(self)?;
        self.unevaluated = outer;
        if !evaluated {
            self.data.bytes.truncate(bytes);
            self.data.pointers.truncate(pointers);
            self.function_name = name;
            (self.frame_used, self.frame_max) = frame;
            self.pending_stmts.truncate(pending);
            self.deferred_calls.truncate(calls);
        } else if !outer {
            while self.deferred_calls.len() > calls {
                let id = self.deferred_calls.pop().unwrap();
                self.mark_called(id);
            }
        }
        Ok(result)
    }

    // BusyBox predicates and glibc CPU masks evaluate an argument once
    // in a local integer. Keep jumps out of the expression tree.
    fn statement_expression(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        let pos = self.bump()?.start;
        if self.function_name.is_none() {
            return Err(Error::at(pos, "statement expression outside a function"));
        }
        self.enter_at(pos)?;
        self.push_scope();
        let outer = std::mem::replace(&mut self.in_stmt_expr, true);
        // A loop or switch inside may be left, but not one around it.
        let loops = std::mem::take(&mut self.loop_depth);
        let switch = self.switch.take();
        let bottom = self.pending_stmts.len();
        let value = loop {
            self.eat(KwExtension)?;
            let item = if self.tok.kind == RBrace {
                break self.node(ast, Expr::Int(0), Ty::VOID, 0)?;
            } else if self.tok.kind == KwStaticAssert {
                self.static_assert(ast)?;
                continue;
            } else if self.starts_type() {
                self.declaration(ast)?
            } else if matches!(
                self.tok.kind,
                KwIf | KwWhile
                    | KwDo
                    | KwFor
                    | KwSwitch
                    | KwCase
                    | KwDefault
                    | KwBreak
                    | KwContinue
                    | KwGoto
                    | KwReturn
                    | LBrace
                    | Semi
            ) || self.tok.kind == Ident && self.starts_assembly()?
            {
                self.stmt(ast)?
            } else {
                let result_pos = self.tok.start;
                let value = self.expr(ast)?;
                self.expect(Semi, "';'")?;
                if self.tok.kind == RBrace {
                    // A record could outlive its slot in the inner scope.
                    let ty = self.types.decay(value.ty);
                    if value.bitfield.is_some()
                        || !matches!(self.types[ty].kind, Kind::Scalar(_) | Kind::Pointer(_))
                    {
                        return Err(Error::at(
                            result_pos,
                            "expected a scalar or void result in statement expression",
                        ));
                    }
                    break self.cast(ast, ty, value)?;
                }
                if self.lints.is_some() {
                    self.lint_unused(ast, value);
                }
                let id = ast.add_stmt(Stmt::Expr(value.id));
                if self.debug {
                    ast.positions.set_stmt(id, Some(result_pos));
                }
                id
            };
            self.pending_stmts.push(item);
        };
        self.in_stmt_expr = outer;
        self.loop_depth = loops;
        self.switch = switch;
        if let Some(lints) = &mut self.lints {
            lints.nested_else = false;
        }
        self.depth -= 1;
        self.expect(RBrace, "'}'")?;
        self.expect(RParen, "')'")?;
        self.pop_scope();
        let list = ast.add_stmt_list(&self.pending_stmts[bottom..]);
        self.pending_stmts.truncate(bottom);
        self.node(
            ast,
            Expr::Sequence(list, value.id),
            value.ty,
            value.height + 2,
        )
    }

    // Every operand passes through here, and its frame stays on the stack
    // for everything nested in it. Keep the rarer forms out of it.
    fn unary(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let value = match self.tok.kind {
            TokenKind::Ident | TokenKind::Number => self.primary(ast)?,
            TokenKind::LParen => {
                // Casts, compound literals and grouped expressions all
                // consume the opening parenthesis. Decide between them on
                // the next token.
                let pos = self.bump()?.start;
                if self.tok.kind == TokenKind::LBrace {
                    self.statement_expression(ast)?
                } else if self.is_type_token() {
                    return self.cast_expression(ast, pos);
                } else {
                    self.finish_paren_expr(ast)?
                }
            }
            _ => return self.operator(ast),
        };
        self.postfix(ast, value)
    }

    #[inline(never)]
    fn cast_expression(&mut self, ast: &mut Ast, pos: u32) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        self.enter_at(pos)?;
        let bottom = self.pending_stmts.len();
        let ty = self.runtime_type(ast)?;
        self.expect(RParen, "')'")?;
        if self.tok.kind == LBrace {
            let value = self.compound_literal(ast, ty, pos)?;
            self.depth -= 1;
            return self.postfix(ast, value);
        }
        let ty = ty.unqualified();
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
        let mut result = self.cast(ast, ty, arg)?;
        if self.pending_stmts.len() != bottom {
            let list = ast.add_stmt_list(&self.pending_stmts[bottom..]);
            self.pending_stmts.truncate(bottom);
            return self.node(ast, Expr::Sequence(list, result.id), ty, result.height + 1);
        }
        // C11 6.3.2.3 also permits an integer constant zero cast to void *.
        if self.types[ty].kind == Kind::Pointer(Ty::VOID) && src.integer() && arg.is_null(ast) {
            result.form = Form::NULL_CAST;
        }
        Ok(result)
    }

    #[inline(never)]
    fn operator(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        if !matches!(
            self.tok.kind,
            Plus | Minus | Bang | Tilde | Star | Amp | PlusPlus | MinusMinus | KwSizeof | KwAlignof
        ) {
            if self.tok.kind == AmpAmp {
                let label = self.label_address(ast)?;
                let ty = self.types.pointer(Ty::VOID);
                return self.node(ast, label, ty, 0);
            }
            let value = self.primary(ast)?;
            return self.postfix(ast, value);
        }
        let tok = self.bump()?;
        self.enter()?;
        if matches!(tok.kind, KwSizeof | KwAlignof) {
            let bottom = self.pending_stmts.len();
            let (ty, height) = self.maybe_evaluated(|parser| {
                let start = parser.tok;
                let paren = parser.eat(LParen)?;
                let v = if paren && parser.is_type_token() {
                    let ty = parser.runtime_type(ast)?;
                    parser.expect(RParen, "')'")?;
                    let dynamic = matches!(parser.types[ty].kind, Kind::Vla(..));
                    if tok.kind != KwSizeof || parser.tok.kind != LBrace {
                        return Ok(((ty, 0), dynamic && tok.kind == KwSizeof));
                    }
                    let value = parser.compound_literal(ast, ty, tok.start)?;
                    parser.postfix(ast, value)?
                } else if tok.kind == KwAlignof {
                    return Err(parser.unexpected_at(start, "a parenthesized type"));
                } else if paren && parser.tok.kind == LBrace {
                    let value = parser.statement_expression(ast)?;
                    parser.postfix(ast, value)?
                } else if paren {
                    let value = parser.finish_paren_expr(ast)?;
                    parser.postfix(ast, value)?
                } else {
                    parser.unary(ast)?
                };
                let ty = v.sizeof_type(ast, tok.start)?;
                let dynamic = matches!(parser.types[ty].kind, Kind::Vla(..));
                if dynamic {
                    parser.pending_stmts.push(ast.add_stmt(Stmt::Expr(v.id)));
                }
                Ok(((ty, v.height), dynamic))
            })?;
            self.depth -= 1;
            let layout = self.types[ty];
            if let Kind::Vla(_, size) = layout.kind {
                if tok.kind == KwAlignof {
                    return self.node(
                        ast,
                        Expr::Number(layout.align.into(), Width::ULong),
                        Ty::ULONG,
                        0,
                    );
                }
                let list = ast.add_stmt_list(&self.pending_stmts[bottom..]);
                self.pending_stmts.truncate(bottom);
                let bytes = ast.add_expr(Expr::Local(size, Width::ULong));
                return self.node(ast, Expr::Sequence(list, bytes), Ty::ULONG, height + 1);
            }
            let size = layout.complete_size(tok.start)?;
            let n = if tok.kind == KwSizeof {
                size
            } else {
                layout.align
            };
            return self.node(ast, Expr::Number(u64::from(n), Width::ULong), Ty::ULONG, 0);
        }
        // C11 6.5.3.2 cancels &* even for null pointers or pointers to
        // incomplete types. No load or object layout is needed.
        if tok.kind == Amp && self.tok.kind == Star {
            let star = self.bump()?;
            let pointer = self.unary(ast)?;
            self.depth -= 1;
            let ty = self.types.decay(pointer.ty);
            if !matches!(self.types[ty].kind, Kind::Pointer(_)) {
                return Err(Error::at(star.start, "cannot dereference a non-pointer"));
            }
            return self.cast(ast, ty, pointer);
        }
        let mut operand = self.unary(ast)?;
        self.depth -= 1;
        if !matches!(tok.kind, Amp | PlusPlus | MinusMinus) {
            operand.ty = self.types.plain(operand.ty);
        }
        let op = match tok.kind {
            Amp => {
                let ty = self.types.pointer(operand.declared());
                if matches!(self.types[operand.ty].kind, Kind::Function(_)) {
                    return Ok(ParsedExpr { ty, ..operand });
                }
                if !operand.place() || operand.bitfield.is_some() {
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
                if let Some(lints) = &mut self.lints {
                    lints.operator(self.tok.start, tok);
                }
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
        let field = operand.extended_field();
        let ty = operand.promoted();
        let operand = self.cast(ast, ty, operand)?;
        if let (UnaryOp::Negate, Expr::Int(value)) = (op, ast.expr(operand.id)) {
            return self.node(ast, Expr::Int(value.wrapping_neg()), Ty::INT, 0);
        }
        let result = self.node(
            ast,
            Expr::Unary(op, operand.id, self.types[ty].width()),
            ty,
            1 + operand.height,
        )?;
        self.field_result(ast, result, field)
    }

    fn deref(&mut self, ast: &mut Ast, pointer: ParsedExpr, pos: u32) -> Result<ParsedExpr, Error> {
        let ty = self.types.decay(pointer.ty);
        let Kind::Pointer(element) = self.types[ty].kind else {
            return Err(Error::at(pos, "cannot dereference a non-pointer"));
        };
        if matches!(self.types[element].kind, Kind::Function(_)) {
            return Ok(ParsedExpr {
                ty: element,
                form: Form::VALUE,
                ..pointer
            });
        }
        if !matches!(self.types[element].kind, Kind::Vla(..)) {
            self.types[element].complete_size(pos)?;
        }
        self.object_node(
            ast,
            Expr::Deref(pointer.id, self.types[element].width()),
            element,
            pointer.height + 1,
        )
    }

    #[inline]
    fn postfix(&mut self, ast: &mut Ast, value: ParsedExpr) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        match self.tok.kind {
            PlusPlus | MinusMinus | LParen | LBracket | Dot | Arrow => {
                self.postfix_chain(ast, value)
            }
            _ => Ok(value),
        }
    }

    fn postfix_chain(&mut self, ast: &mut Ast, mut value: ParsedExpr) -> Result<ParsedExpr, Error> {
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
                    if self.lints.is_some() {
                        self.lint_subscript(tok.start, index);
                    }
                    let address = self.operation(ast, BinaryOp::Add, value, index, tok.start)?;
                    value = self.deref(ast, address, tok.start)?;
                }
                Dot | Arrow => {
                    self.bump()?;
                    let member = self.expect(Ident, "a member name")?;
                    if tok.kind == Arrow {
                        value = self.deref(ast, value, tok.start)?;
                    }
                    let name = self.text(member);
                    let quals = value.form.quals();
                    let field = self.types.field(value.ty, quals, name, member.start)?;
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
                    let place = value.place();
                    value = self.object_node(
                        ast,
                        Expr::Deref(address, field.width(&self.types)),
                        field.ty,
                        height + 1,
                    )?;
                    if !place {
                        value.form = Form::VALUE.with(value.form.quals());
                    }
                    value.bitfield = field.bits;
                }
                _ => return Ok(value),
            }
        }
    }

    fn increment(
        &mut self,
        ast: &mut Ast,
        operand: ParsedExpr,
        op: Token,
        postfix: bool,
    ) -> Result<ParsedExpr, Error> {
        if matches!(self.types[operand.ty].kind, Kind::Atomic(..)) && operand.place() {
            self.modifiable(operand, op.start)?;
            return self.atomic_increment(ast, operand, op, postfix);
        }
        if !operand.place()
            || !(operand.ty.arithmetic() || matches!(self.types[operand.ty].kind, Kind::Pointer(_)))
        {
            return Err(Error::at(
                op.start,
                format!("the operand of '{}' must be a variable", self.text(op)),
            ));
        }
        self.modifiable(operand, op.start)?;
        let (step, stride) = match self.types[operand.ty].kind {
            Kind::Pointer(element) if element.unqualified() == Ty::VOID => (1, None),
            Kind::Pointer(element) => match self.types[element].kind {
                Kind::Vla(_, slot) => (1, Some(slot)),
                _ => (self.types[element].stride(op.start)? as i32, None),
            },
            _ => (1, None),
        };
        let delta = if op.kind == TokenKind::PlusPlus {
            step
        } else {
            -step
        };
        let mut result = self.node(
            ast,
            Expr::Increment {
                target: operand.id,
                delta,
                stride,
                postfix,
            },
            operand.ty,
            operand.height + 1,
        )?;
        result.bitfield = operand.bitfield;
        Ok(result)
    }

    // Keep frequent leaves out of the larger builtin and call parser.
    #[inline]
    fn primary(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let tok = self.tok;
        if tok.kind == TokenKind::Number {
            self.bump()?;
            let bytes = self.lexer.bytes(tok);
            if let Some(value) = numbers::small_decimal(bytes) {
                return self.node(ast, Expr::Int(value), Ty::INT, 0);
            }
            let (expr, ty) =
                numbers::literal(self.text(tok)).map_err(|msg| Error::at(tok.start, msg))?;
            return self.node(ast, expr, ty, 0);
        }
        if tok.kind == TokenKind::Ident && self.names.len() == 0 {
            let bytes = self.lexer.bytes(tok);
            if !bytes.starts_with(b"__") && bytes != b"alloca" {
                if let Some(local) = self.local(bytes) {
                    if local.ty == Ty::INT && local.data.is_none() {
                        let slot = local.slot;
                        self.bump()?;
                        let value = self.node(ast, Expr::Local(slot, Width::Int), Ty::INT, 0)?;
                        if self.lints.is_some() {
                            self.lint_use(self.text(tok), Some(value.id));
                        }
                        if self.tok.kind == TokenKind::LParen {
                            return self.call(ast, value, tok);
                        }
                        return Ok(value);
                    }
                }
            }
        }
        self.other_primary(ast)
    }

    fn other_primary(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let tok = self.tok;
        match tok.kind {
            TokenKind::CharLiteral => {
                self.bump()?;
                let value = crate::lexer::character(self.lexer.bytes(tok), tok)?;
                match self.literal_element(tok) {
                    ty @ (Ty::USHORT | Ty::UINT) => {
                        let bits = u64::from(value as u32);
                        self.node(ast, Expr::Number(bits, self.types[ty].width()), ty, 0)
                    }
                    // Both plain and L'x' constants have type int.
                    _ => self.node(ast, Expr::Int(value), Ty::INT, 0),
                }
            }
            TokenKind::StringLiteral => {
                let element = self.literal_element(tok);
                let (data, len) = self.string(None)?;
                let count = len / self.types[element].size;
                let ty = self.types.array(element, Some(count), tok.start)?;
                let mut value = self.node(ast, Expr::Global(data, Width::Block(len)), ty, 0)?;
                value.form = Form::STRING;
                Ok(value)
            }
            // GNU C: this only silences warnings about the expression.
            TokenKind::KwExtension => {
                self.enter()?;
                self.bump()?;
                let value = self.unary(ast)?;
                self.depth -= 1;
                Ok(value)
            }
            TokenKind::KwGeneric => {
                let mut value = self.generic(ast)?;
                if value.form == Form::STRING {
                    value.form = Form::PLACE;
                }
                Ok(value)
            }
            TokenKind::Ident => {
                self.bump()?;
                let name = self.text(tok);
                // C11 6.4.2.2 gives __func__ a single static array per body.
                if name == "__func__" {
                    if let Some((function, data)) = &mut self.function_name {
                        let size = function.len() + 1;
                        if self.data.bytes.len() + size > i32::MAX as usize {
                            return Err(Error::at(tok.start, "static storage is too large"));
                        }
                        let data = *data.get_or_insert_with(|| {
                            let start = self.data.bytes.len();
                            self.data.bytes.extend_from_slice(function.as_bytes());
                            self.data.bytes.push(0);
                            DataRef::Bytes(start as u32)
                        });
                        let ty = Ty::CHAR.with(Quals::CONST);
                        let ty = self.types.array(ty, Some(size as u32), tok.start)?;
                        return self.node(ast, Expr::Global(data, self.types[ty].width()), ty, 0);
                    }
                }
                let is_call = self.tok.kind == TokenKind::LParen;
                if is_call
                    && (name == "__builtin_alloca"
                        || name == "alloca"
                            && !self.func_ids.contains_key(name)
                            && self.local(name.as_bytes()).is_none()
                            && !self.globals.contains_key(name))
                {
                    if self.function_name.is_none() {
                        return Err(Error::at(tok.start, "alloca outside a function"));
                    }
                    self.bump()?;
                    let pos = self.tok.start;
                    let arg = self.assignment(ast)?;
                    self.expect(TokenKind::RParen, "')'")?;
                    let size = self.convert(ast, Ty::ULONG, arg, pos)?;
                    ast.has_alloca = true;
                    let ty = self.types.pointer(Ty::VOID);
                    return self.node(ast, Expr::Alloca(size.id), ty, size.height + 1);
                }
                if is_call && name.starts_with("__b") {
                    let swap = match name {
                        "__builtin_bswap16" | "__bswap_16" => Some(Ty::USHORT),
                        "__builtin_bswap32" | "__bswap_32" => Some(Ty::UINT),
                        "__builtin_bswap64" | "__bswap_64" => Some(Ty::ULONG),
                        _ => None,
                    };
                    if let Some(ty) = swap {
                        self.bump()?;
                        let pos = self.tok.start;
                        let arg = self.assignment(ast)?;
                        self.expect(TokenKind::RParen, "')'")?;
                        let arg = self.convert(ast, ty, arg, pos)?;
                        return self.node(
                            ast,
                            Expr::Unary(UnaryOp::ByteSwap, arg.id, self.types[ty].width()),
                            ty,
                            arg.height + 1,
                        );
                    }
                }
                // glibc's conversions between equal byte orders call inline
                // functions, which kqcc does not import from its headers.
                if is_call && name.starts_with("__uint") {
                    let ty = match name {
                        "__uint16_identity" => Some(Ty::USHORT),
                        "__uint32_identity" => Some(Ty::UINT),
                        "__uint64_identity" => Some(Ty::ULONG),
                        _ => None,
                    };
                    if let Some(ty) = ty {
                        self.bump()?;
                        let pos = self.tok.start;
                        let arg = self.assignment(ast)?;
                        self.expect(TokenKind::RParen, "')'")?;
                        return self.convert(ast, ty, arg, pos);
                    }
                }
                if is_call && name == "__builtin_offsetof" {
                    return self.offsetof(ast, tok.start);
                }
                if is_call && name.starts_with("__builtin_") {
                    if let Some(value) = self.intrinsic(ast, tok)? {
                        return Ok(value);
                    }
                }
                if is_call && name.starts_with("__atomic_") {
                    return self.atomic_builtin(ast, tok);
                }
                if is_call && name.starts_with("__sync_") {
                    return self.sync_builtin(ast, tok);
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
                match self.visible_name(name) {
                    Some(specifiers::Meaning::Enumerator(n, ty)) => {
                        let expr = if ty == Ty::INT {
                            Expr::Int(n as i32)
                        } else {
                            Expr::Number(n, self.types[ty].width())
                        };
                        return self.node(ast, expr, ty, 0);
                    }
                    Some(specifiers::Meaning::Alias(..)) => {
                        return Err(Error::at(
                            tok.start,
                            format!("expected an expression, found type name '{name}'"),
                        ));
                    }
                    None => {}
                }
                let object = if let Some(local) = self.local(name.as_bytes()) {
                    let width = self.types[local.ty].width();
                    let expr = match local.data {
                        Some(DataRef::Function(id)) => Expr::Function(id),
                        Some(data) => self.stored(ast, data, width),
                        None if matches!(self.types[local.ty].kind, Kind::Vla(..)) => {
                            let ptr = ast.add_expr(Expr::Local(local.slot, Width::Pointer));
                            Expr::Deref(ptr, width)
                        }
                        None => Expr::Local(local.slot, width),
                    };
                    Some((local.ty, expr))
                } else if self.block_only.contains(name) {
                    None
                } else if let Some(&(ty, data)) = self.globals.get(name) {
                    Some((ty, self.stored(ast, data, self.types[ty].width())))
                } else {
                    self.func_ids
                        .get(name)
                        .map(|&id| (self.funcs[id.0 as usize].ty, Expr::Function(id)))
                };
                let value = if let Some((ty, expr)) = object {
                    if let Expr::Function(id) = expr {
                        if self.unevaluated {
                            self.deferred_calls.push(id);
                        } else {
                            self.mark_called(id);
                        }
                    }
                    let value = self.object_node(ast, expr, ty, 0)?;
                    if self.lints.is_some() {
                        self.lint_use(name, Some(value.id));
                    }
                    value
                } else if is_call {
                    return Err(undeclared_call(tok.start, name));
                } else {
                    return Err(self.undeclared(tok.start, name));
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

    #[cold]
    fn undeclared(&self, pos: u32, name: &str) -> Error {
        // Two names in a row can only start a declaration.
        if self.tok.kind == TokenKind::Ident {
            let msg = format!("unknown type name '{name}'");
            return Error::at(pos, msg).ask(Question::Type(name.into()));
        }
        let msg = format!("use of undeclared variable '{name}'");
        Error::at(pos, msg).ask(Question::Variable(name.into()))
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
            Kind::Atomic(plain, _) => match self.types[plain].kind {
                Kind::Pointer(target) => target,
                _ => plain,
            },
            _ => callee.ty,
        };
        if !matches!(self.types[ty].kind, Kind::Function(_)) {
            return Err(Error::at(
                token.start,
                format!("'{name}' is a variable, not a function"),
            )
            .previous(name));
        }
        self.bump()?;
        let base = self.pending_exprs.len();
        let mut height = callee.height + 1;
        let sig = self.types.signature(ty);
        let (required, result, variadic) = (sig.params.len(), sig.result, sig.variadic);
        let value = self.result_value(result, token.start)?;
        let mut regs = Registers::arguments(value);
        let mut stack_words = 0usize;
        let mut format = match &self.lints {
            Some(_) => self.format_check(ast, callee.id),
            None => None,
        };
        if !self.eat(TokenKind::RParen)? {
            loop {
                let first = self.tok;
                let pos = first.start;
                let mut arg = self.assignment(ast)?;
                let form = arg.form;
                let n = self.pending_exprs.len() - base;
                if let Some(&param) = self.types.signature(ty).params.get(n) {
                    arg = self.convert(ast, param, arg, pos)?;
                } else if variadic {
                    arg.ty = self.types.decay(arg.ty);
                    if arg.ty == Ty::VOID {
                        return Err(Error::at(pos, "expected a value for variadic argument"));
                    }
                    let promoted = if arg.ty == Ty::FLOAT {
                        Ty::DOUBLE
                    } else if arg.ty.integer() {
                        arg.promoted()
                    } else {
                        arg.ty
                    };
                    arg = self.cast(ast, promoted, arg)?;
                }
                if let Some(check) = &mut format {
                    check.argument(self, ast, n, ParsedExpr { form, ..arg }, first);
                }
                height = height.max(1 + arg.height);
                let abi = self.types.abi(arg.ty, pos)?;
                let register = regs.allocate(abi);
                let pad_before = register.is_none() && abi.align16 && stack_words % 2 != 0;
                if register.is_none() {
                    stack_words += usize::from(pad_before) + abi.width.words() as usize;
                }
                self.pending_exprs.push(Argument {
                    id: arg.id,
                    abi,
                    register,
                    pad_before,
                });
                if !self.eat(TokenKind::Comma)? {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "')'")?;
        }
        let given = self.pending_exprs.len() - base;
        if given < required || (!variadic && given > required) {
            return Err(argument_count(token.start, name, required, given));
        }
        if let Some(check) = format {
            self.finish_format(&check);
        }
        let args = ast.add_expr_list(&self.pending_exprs[base..]);
        self.pending_exprs.truncate(base);
        self.node(
            ast,
            Expr::Call(callee.id, args, value, variadic),
            result,
            height,
        )
    }
}

#[cold]
fn argument_count(pos: u32, name: &str, required: usize, given: usize) -> Error {
    let given = if given == 1 {
        "1 was".to_string()
    } else {
        format!("{given} were")
    };
    let required = plural(required, "argument");
    let msg = format!("'{name}' takes {required}, but {given} given");
    Error::at(pos, msg).previous(name)
}

impl ParsedExpr {
    fn place(self) -> bool {
        self.form.place()
    }

    /// The type of the object, for `&` and `typeof`.
    pub(super) fn declared(self) -> Ty {
        self.ty.with(self.form.quals())
    }

    pub(super) fn is_null(self, ast: &Ast) -> bool {
        self.form == Form::NULL_CAST
            || self.ty.integer() && constants::integer(ast, self.id) == Some(0)
    }

    fn sizeof_type(self, ast: &Ast, pos: u32) -> Result<Ty, Error> {
        let Some(field) = self.bitfield else {
            return Ok(self.ty);
        };
        if matches!(ast.expr(self.id), Expr::Deref(..)) {
            return Err(Error::at(pos, "sizeof applied to a bit-field"));
        }
        // GCC sizes non-lvalue results such as (s.b = 1) by field precision.
        Ok(match field.bits {
            ..=8 => Ty::CHAR,
            9..=16 => Ty::SHORT,
            17..=32 => Ty::INT,
            _ => Ty::LONG,
        })
    }

    pub(super) fn extended_field(self) -> Option<BitField> {
        self.bitfield.filter(|f| (33..64).contains(&f.bits))
    }

    // GCC gives a 33..63-bit field a rank above int but below long.
    // The wider type wins, with unsigned winning a tie in precision.
    fn usual(self, other: Self) -> (Ty, Option<BitField>) {
        let a = self.promoted();
        let b = other.promoted();
        let wide = |ty: Ty| !matches!(ty, Ty::INT | Ty::UINT);
        let field = match (self.extended_field(), other.extended_field()) {
            (None, None) => return (a.usual(b), None),
            (Some(_), None) if wide(b) => return (b, None),
            (None, Some(_)) if wide(a) => return (a, None),
            (Some(x), Some(y)) if (y.bits, !y.signed) > (x.bits, !x.signed) => y,
            (Some(x), _) | (_, Some(x)) => x,
        };
        (if field.signed { Ty::LONG } else { Ty::ULONG }, Some(field))
    }

    pub(super) fn promoted(self) -> Ty {
        if let Some(field) = self.bitfield {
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

// Suggest the relevant header without guessing which declarations a
// particular libc exposes. Never infer a prototype from a function name.
#[cold]
fn undeclared_call(pos: u32, name: &str) -> Error {
    let hint = match name {
        "read" | "write" | "close" | "lseek" => ". Check that <unistd.h> is included",
        "fileno" | "fdopen" | "popen" | "pclose" => {
            ". Check <stdio.h> and define _POSIX_C_SOURCE=200809L before including headers"
        }
        "lstat" => {
            ". Check <sys/stat.h> and define _POSIX_C_SOURCE=200809L before including headers"
        }
        _ => "",
    };
    let error = Error::at(pos, format!("call to undeclared function '{name}'{hint}"));
    if hint.is_empty() {
        error.ask(Question::Function(name.into()))
    } else {
        error
    }
}
