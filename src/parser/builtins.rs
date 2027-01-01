//! Builtins with special argument and result types.

use super::*;
use crate::ast::AtomicOp;

impl Parser<'_, '_> {
    pub(super) fn generic(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        let pos = self.bump()?.start;
        self.expect(LParen, "'('")?;
        let controlling = self.maybe_evaluated(|parser| Ok((parser.assignment(ast)?, false)))?;
        // Match the field's precision without promoting it. A nonstandard
        // width has no corresponding named type in a generic association.
        let ty = match controlling.bitfield {
            None => Some(self.types.decay(controlling.ty)),
            Some(f) if f.boolean || f.bits == f.bytes * 8 => Some(controlling.ty),
            Some(f) => match f.bits {
                8 => Some(if f.signed { Ty::SCHAR } else { Ty::UCHAR }),
                16 => Some(if f.signed { Ty::SHORT } else { Ty::USHORT }),
                32 => Some(if f.signed { Ty::INT } else { Ty::UINT }),
                _ => None,
            },
        };
        let mut choices = Vec::new();
        let mut selected = None;
        let mut default = None;
        loop {
            self.expect(Comma, "','")?;
            let start = self.tok.start;
            let key = if self.eat(KwDefault)? {
                None
            } else {
                let key = self.type_name(ast)?;
                self.types[key].complete_size(start)?;
                Some(key)
            };
            if choices.iter().any(|&old| match (old, key) {
                (Some(a), Some(b)) => self.types.composite(a, b).is_some(),
                _ => old == key,
            }) {
                return Err(Error::at(start, "duplicate generic association"));
            }
            choices.push(key);
            self.expect(Colon, "':'")?;
            let expr = self.assignment(ast)?;
            if key.is_none() {
                default = Some(expr);
            } else if key
                .zip(ty)
                .is_some_and(|(k, t)| self.types.composite(k, t).is_some())
            {
                if selected.is_some() {
                    return Err(Error::at(start, "multiple matching generic associations"));
                }
                selected = Some(expr);
            }
            if self.eat(RParen)? {
                break;
            }
        }
        selected
            .or(default)
            .ok_or_else(|| Error::at(pos, "no matching generic association"))
    }

    pub(super) fn offsetof(&mut self, ast: &mut Ast, pos: u32) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        self.bump()?;
        let mut ty = self.type_name(ast)?;
        self.expect(Comma, "','")?;
        let mut offset = 0u64;
        loop {
            let member = self.expect(Ident, "a member name")?;
            let field = self
                .types
                .field(ty, Quals::NONE, self.text(member), member.start)?;
            if field.bits.is_some() {
                return Err(Error::at(pos, "cannot take the offset of a bit-field"));
            }
            offset += u64::from(field.offset);
            ty = field.ty;
            while self.eat(LBracket)? {
                let Kind::Array(element, count) = self.types[ty].kind else {
                    return Err(Error::at(pos, "expected an array member"));
                };
                let index = self.assignment(ast)?;
                let i = constants::integer(ast, index.id)
                    .and_then(|i| u32::try_from(i).ok())
                    .filter(|&i| count.is_none_or(|n| n == 0 || i < n))
                    .ok_or_else(|| Error::at(pos, "invalid array index in offsetof"))?;
                offset += u64::from(self.types[element].size) * u64::from(i);
                ty = element;
                self.expect(RBracket, "']'")?;
            }
            if !self.eat(Dot)? {
                break;
            }
        }
        self.expect(RParen, "')'")?;
        self.node(ast, Expr::Number(offset, Width::ULong), Ty::ULONG, 0)
    }

    pub(super) fn atomic_builtin(
        &mut self,
        ast: &mut Ast,
        token: Token,
    ) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        let name = self.text(token);
        self.bump()?;
        let pos = self.tok.start;
        let address = self.assignment(ast)?;
        let pointer = self.types.decay(address.ty);
        let ty = match self.types[pointer].kind {
            Kind::Pointer(ty) if ty.unqualified().integer() && self.types[ty].size >= 4 => {
                ty.unqualified()
            }
            _ => {
                return Err(Error::at(
                    pos,
                    "expected a pointer to a 32-bit or 64-bit integer",
                ));
            }
        };
        let width = self.types[ty].width();
        self.expect(Comma, "','")?;
        if name == "__atomic_compare_exchange_n" {
            let pos = self.tok.start;
            let expected = self.assignment(ast)?;
            let target = self.types.decay(expected.ty);
            if !self.types.similar(target, pointer) {
                return Err(Error::at(
                    pos,
                    "expected a pointer matching the atomic integer type",
                ));
            }
            self.expect(Comma, "','")?;
            let pos = self.tok.start;
            let desired = self.assignment(ast)?;
            let desired = self.convert(ast, ty, desired, pos)?;
            self.expect(Comma, "','")?;
            // A strong exchange also satisfies a weak request. Require a
            // constant so that discarding this operand loses no effects.
            let pos = self.tok.start;
            let weak = self.assignment(ast)?;
            if constants::integer(ast, weak.id).is_none() {
                return Err(Error::at(pos, "expected a constant weak flag"));
            }
            self.expect(Comma, "','")?;
            let success = self.order_value(ast)?;
            self.expect(Comma, "','")?;
            let pos = self.tok.start;
            if self.atomic_order(ast)? && !success {
                return Err(Error::at(pos, "failure memory order exceeds success order"));
            }
            return self.node(
                ast,
                Expr::CompareExchange(address.id, expected.id, desired.id, width),
                Ty::BOOL,
                1 + address.height.max(expected.height).max(desired.height),
            );
        }
        if name == "__atomic_load_n" {
            self.atomic_order(ast)?;
            return self.node(
                ast,
                Expr::AtomicLoad(address.id, width),
                ty,
                address.height + 1,
            );
        }

        let pos = self.tok.start;
        let value = self.assignment(ast)?;
        let value = self.convert(ast, ty, value, pos)?;
        self.expect(Comma, "','")?;
        let seq_cst = self.atomic_order(ast)?;
        let (op, result) = match name {
            "__atomic_store_n" => (AtomicOp::Store { seq_cst }, Ty::VOID),
            "__atomic_fetch_add" => (AtomicOp::FetchAdd, ty),
            "__atomic_add_fetch" => (AtomicOp::AddFetch, ty),
            "__atomic_sub_fetch" => (AtomicOp::SubFetch, ty),
            _ => {
                return Err(Error::at(
                    token.start,
                    format!("unsupported atomic operation '{name}'"),
                ));
            }
        };
        self.node(
            ast,
            Expr::AtomicUpdate(op, address.id, value.id, width),
            result,
            1 + address.height.max(value.height),
        )
    }

    fn atomic_order(&mut self, ast: &mut Ast) -> Result<bool, Error> {
        let order = self.order_value(ast)?;
        self.expect(TokenKind::RParen, "')'")?;
        Ok(order)
    }

    fn order_value(&mut self, ast: &mut Ast) -> Result<bool, Error> {
        let pos = self.tok.start;
        let order = self.assignment(ast)?;
        match constants::integer(ast, order.id) {
            Some(0) if order.ty.integer() => Ok(false),
            Some(5) if order.ty.integer() => Ok(true),
            _ => Err(Error::at(
                pos,
                "expected __ATOMIC_RELAXED or __ATOMIC_SEQ_CST",
            )),
        }
    }

    fn va_list(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        let arg = self.assignment(ast)?;
        let (ty, list) = (self.types.decay(arg.ty), self.types.decay(Ty::VA_LIST));
        if !self.types.similar(ty, list) {
            return Err(Error::at(pos, "expected a va_list"));
        }
        Ok(arg)
    }

    pub(super) fn va_builtin(&mut self, ast: &mut Ast, token: Token) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        self.bump()?;
        let list = self.va_list(ast)?;
        let mut height = list.height;
        let mut ty = Ty::VOID;
        let expr = match self.text(token) {
            "__builtin_va_start" => {
                if !self.variadic || self.scopes.is_empty() {
                    return Err(Error::at(
                        token.start,
                        "va_start requires a variadic function",
                    ));
                }
                self.expect(Comma, "','")?;
                let last = self.expect(Ident, "the last named parameter")?;
                if Some(self.text(last)) != self.last_param {
                    return Err(Error::at(
                        last.start,
                        "va_start requires the last named parameter",
                    ));
                }
                Expr::VaStart(list.id)
            }
            "__builtin_va_copy" => {
                self.expect(Comma, "','")?;
                let src = self.va_list(ast)?;
                height = height.max(src.height);
                Expr::VaCopy(list.id, src.id)
            }
            "__builtin_va_arg" => {
                self.expect(Comma, "','")?;
                let pos = self.tok.start;
                ty = self.type_name(ast)?.unqualified();
                if !(ty.integer() && ty.promote() == ty
                    || matches!(ty, Ty::DOUBLE | Ty::LONG_DOUBLE)
                    || matches!(self.types[ty].kind, Kind::Pointer(_) | Kind::Struct(_)))
                {
                    return Err(Error::at(
                        pos,
                        "va_arg requires a promoted scalar type or a fixed-size record",
                    ));
                }
                Expr::VaArg(list.id, self.result_value(ty, pos)?)
            }
            _ => Expr::VaEnd(list.id),
        };
        self.expect(RParen, "')'")?;
        self.node(ast, expr, ty, height + 1)
    }
}
