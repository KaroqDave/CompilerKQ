//! `__builtin_*` functions on numbers, types and control flow. The ones for
//! variable arguments and member offsets are in `builtins`.

use super::specifiers::Origin;
use super::*;
use crate::ast::Arithmetic;

impl Parser<'_, '_> {
    /// Parses a call of a builtin function, or returns None without reading
    /// anything if kqcc does not know the name.
    pub(super) fn intrinsic(
        &mut self,
        ast: &mut Ast,
        token: Token,
    ) -> Result<Option<ParsedExpr>, Error> {
        let name = &self.text(token)["__builtin_".len()..];
        let bits = |name: &str| match name {
            "" => Some(Ty::UINT),
            "l" => Some(Ty::ULONG),
            "ll" => Some(Ty::ULLONG),
            _ => None,
        };
        for prefix in ["popcount", "parity", "clz", "ctz", "ffs"] {
            if let Some(ty) = name.strip_prefix(prefix).and_then(bits) {
                self.bump()?;
                let value = self.integer_bits(ast, prefix, ty)?;
                return Ok(Some(value));
            }
        }
        if let Some(name) = name.strip_suffix("_overflow") {
            let Some((op, ty)) = overflow(name) else {
                return Ok(None);
            };
            self.bump()?;
            return self.overflow(ast, op, ty).map(Some);
        }
        let parse = match name {
            "expect" => Self::expect_hint,
            "unreachable" | "trap" => Self::trap,
            "ia32_pause" => Self::pause,
            "constant_p" => Self::constant_p,
            "types_compatible_p" => Self::types_compatible,
            "choose_expr" => Self::choose,
            "frame_address" => Self::frame_address,
            "return_address" => Self::return_address,
            "prefetch" => Self::prefetch,
            "assume_aligned" => Self::assume_aligned,
            "object_size" => Self::object_size,
            _ => return Ok(None),
        };
        self.bump()?;
        parse(self, ast).map(Some)
    }

    fn last_argument(&mut self, ast: &mut Ast, ty: Ty) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        let value = self.assignment(ast)?;
        self.expect(TokenKind::RParen, "')'")?;
        self.convert(ast, ty, value, pos)
    }

    fn constant_argument(&mut self, ast: &mut Ast) -> Result<i128, Error> {
        let pos = self.tok.start;
        let value = self.assignment(ast)?;
        constants::integer(ast, value.id)
            .filter(|_| value.ty.integer())
            .ok_or_else(|| Error::at(pos, "expected an integer constant"))
    }

    // Every operation works on 64 bits. An unsigned int keeps its value.
    fn integer_bits(&mut self, ast: &mut Ast, name: &str, ty: Ty) -> Result<ParsedExpr, Error> {
        let value = self.last_argument(ast, ty)?;
        let value = self.cast(ast, Ty::ULONG, value)?;
        let op = match name {
            "clz" => UnaryOp::ClzLong,
            "ctz" => UnaryOp::CtzLong,
            "ffs" => UnaryOp::FfsLong,
            _ => UnaryOp::PopCount,
        };
        let expr = Expr::Unary(op, value.id, Width::ULong);
        let result = self.node(ast, expr, Ty::INT, value.height + 1)?;
        let (op, operand) = match name {
            "clz" if ty == Ty::UINT => (BinaryOp::Sub, 32),
            "parity" => (BinaryOp::BitAnd, 1),
            _ => return Ok(result),
        };
        let operand = ast.add_expr(Expr::Int(operand));
        self.node(
            ast,
            Expr::Binary(op, result.id, operand, Width::Int),
            Ty::INT,
            result.height + 1,
        )
    }

    fn overflow(
        &mut self,
        ast: &mut Ast,
        op: Arithmetic,
        ty: Option<Ty>,
    ) -> Result<ParsedExpr, Error> {
        let mut operand = || -> Result<(ParsedExpr, bool), Error> {
            let pos = self.tok.start;
            let mut value = self.assignment(ast)?;
            self.expect(TokenKind::Comma, "','")?;
            if let Some(ty) = ty {
                value = self.convert(ast, ty, value, pos)?;
            }
            value.ty = self.types.decay(value.ty);
            if !value.ty.integer() {
                return Err(Error::at(pos, "expected an integer operand"));
            }
            let signed = !value.promoted().unsigned();
            let wide = if signed { Ty::LONG } else { Ty::ULONG };
            Ok((self.cast(ast, wide, value)?, signed))
        };
        let (left, left_signed) = operand()?;
        let (right, right_signed) = operand()?;
        let pos = self.tok.start;
        let result = self.assignment(ast)?;
        self.expect(TokenKind::RParen, "')'")?;
        let pointer = self.types.decay(result.ty);
        let target = match self.types[pointer].kind {
            Kind::Pointer(target)
                if !target.quals().contains(Quals::CONST)
                    && target.unqualified().integer()
                    && target.unqualified() != Ty::BOOL =>
            {
                target.unqualified()
            }
            _ => return Err(Error::at(pos, "expected a pointer to an integer")),
        };
        if ty.is_some_and(|ty| ty != target) {
            return Err(Error::at(pos, "the result has a different type"));
        }
        self.node(
            ast,
            Expr::Overflow {
                op,
                left: left.id,
                right: right.id,
                signed: (left_signed, right_signed),
                result: result.id,
                width: self.types[target].width(),
            },
            Ty::BOOL,
            1 + left.height.max(right.height).max(result.height),
        )
    }

    fn expect_hint(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        let value = self.assignment(ast)?;
        let value = self.convert(ast, Ty::LONG, value, pos)?;
        self.expect(TokenKind::Comma, "','")?;
        self.constant_argument(ast)?;
        self.expect(TokenKind::RParen, "')'")?;
        Ok(ParsedExpr {
            form: Form::VALUE,
            ..value
        })
    }

    // Reaching an unreachable point is undefined. Stopping there is easier
    // to debug than running into the next function.
    fn trap(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        self.expect(TokenKind::RParen, "')'")?;
        self.node(ast, Expr::Trap, Ty::VOID, 0)
    }

    fn pause(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        self.expect(TokenKind::RParen, "')'")?;
        self.node(ast, Expr::Pause, Ty::VOID, 0)
    }

    fn constant_p(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let value = self.maybe_evaluated(|parser| Ok((parser.assignment(ast)?, false)))?;
        self.expect(TokenKind::RParen, "')'")?;
        let constant = value.form == Form::STRING || constants::number(ast, value.id);
        self.node(ast, Expr::Int(constant.into()), Ty::INT, 0)
    }

    fn types_compatible(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let a = self.type_name(ast)?;
        let first = self.origin;
        self.expect(TokenKind::Comma, "','")?;
        let pos = self.tok.start;
        let b = self.type_name(ast)?;
        self.expect(TokenKind::RParen, "')'")?;
        // Top-level qualifiers, including _Atomic, do not matter.
        let (a, b) = (self.types.plain(a), self.types.plain(b));
        let mut same = self.types.composite(a, b).is_some();
        // gcc: an enum is compatible with its integer type, but not with
        // another enum.
        if same {
            // A declaration that the function does not mention, such as that
            // of a member, can change the answer. The incremental cache must
            // not reuse it.
            if let Some(effects) = &mut self.effects {
                effects.declares = true;
            }
            same = match (first, self.origin) {
                (Origin::Plain, _) | (_, Origin::Plain) => true,
                // The origins do not tell which parameters have an enum.
                _ if self.types.function_base(a) => self.unrelated_enums(a, pos)?,
                (Origin::Enum(a), Origin::Enum(b)) => a == b,
                _ => self.unrelated_enums(a, pos)?,
            };
        }
        self.node(ast, Expr::Int(same.into()), Ty::INT, 0)
    }

    /// Without knowing where two equal types come from, they are compatible
    /// unless there are several enums to choose from.
    fn unrelated_enums(&mut self, ty: Ty, pos: u32) -> Result<bool, Error> {
        if self.enums_of(ty) > Some(1) {
            return Err(Error::at(
                pos,
                "cannot tell whether these types come from the same enum; name the enum or its integer type",
            ));
        }
        Ok(true)
    }

    /// Only the chosen operand counts, with its own type.
    fn choose(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let first = self.constant_argument(ast)? != 0;
        let mut chosen = None;
        for active in [first, !first] {
            self.expect(TokenKind::Comma, "','")?;
            let value = self.maybe_evaluated(|parser| Ok((parser.assignment(ast)?, active)))?;
            if active {
                chosen = Some(value);
            }
        }
        self.expect(TokenKind::RParen, "')'")?;
        Ok(chosen.expect("one operand is active"))
    }

    fn frame_address(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        self.current_frame(ast)?;
        let ty = self.types.pointer(Ty::VOID);
        self.node(ast, Expr::FrameAddress, ty, 0)
    }

    fn return_address(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        self.current_frame(ast)?;
        let ty = self.types.pointer(Ty::VOID);
        let frame = ast.add_expr(Expr::FrameAddress);
        let eight = ast.add_expr(Expr::Int(8));
        let address = ast.add_expr(Expr::Binary(
            BinaryOp::PtrAdd(1),
            frame,
            eight,
            Width::Pointer,
        ));
        let mut value = self.node(ast, Expr::Deref(address, Width::Pointer), ty, 2)?;
        value.form = Form::VALUE;
        Ok(value)
    }

    fn current_frame(&mut self, ast: &mut Ast) -> Result<(), Error> {
        let pos = self.tok.start;
        if self.constant_argument(ast)? != 0 {
            return Err(Error::at(pos, "only the current frame is supported"));
        }
        if self.function_name.is_none() {
            return Err(Error::at(pos, "expected a function around this call"));
        }
        self.expect(TokenKind::RParen, "')'")?;
        Ok(())
    }

    fn prefetch(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        let address = self.assignment(ast)?;
        let ty = self.types.decay(address.ty);
        if !matches!(self.types[ty].kind, Kind::Pointer(_)) {
            return Err(Error::at(pos, "expected a pointer"));
        }
        while self.eat(TokenKind::Comma)? {
            self.constant_argument(ast)?;
        }
        self.expect(TokenKind::RParen, "')'")?;
        self.cast(ast, Ty::VOID, address)
    }

    fn assume_aligned(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        let address = self.assignment(ast)?;
        let ty = self.types.pointer(Ty::VOID);
        let address = self.convert(ast, ty, address, pos)?;
        self.expect(TokenKind::Comma, "','")?;
        self.constant_argument(ast)?;
        if self.eat(TokenKind::Comma)? {
            self.constant_argument(ast)?;
        }
        self.expect(TokenKind::RParen, "')'")?;
        Ok(address)
    }

    /// kqcc never knows how large an object is. gcc has a value for that.
    fn object_size(&mut self, ast: &mut Ast) -> Result<ParsedExpr, Error> {
        self.maybe_evaluated(|parser| Ok((parser.assignment(ast)?, false)))?;
        self.expect(TokenKind::Comma, "','")?;
        let pos = self.tok.start;
        let size = match self.constant_argument(ast)? {
            0 | 1 => u64::MAX,
            2 | 3 => 0,
            _ => return Err(Error::at(pos, "expected an object size type from 0 to 3")),
        };
        self.expect(TokenKind::RParen, "')'")?;
        self.node(ast, Expr::Number(size, Width::ULong), Ty::ULONG, 0)
    }
}

// Splits for example "uaddl" into the operation and its type. The plain
// names accept any integer types and compute with unlimited precision.
fn overflow(name: &str) -> Option<(Arithmetic, Option<Ty>)> {
    let (signed, rest) = match name.as_bytes() {
        [b'u', ..] => (Some(false), &name[1..]),
        [b's', b's' | b'a' | b'm', ..] => (Some(true), &name[1..]),
        _ => (None, name),
    };
    let op = match rest.get(..3)? {
        "add" => Arithmetic::Add,
        "sub" => Arithmetic::Sub,
        "mul" => Arithmetic::Mul,
        _ => return None,
    };
    let ty = match (signed, &rest[3..]) {
        (None, "") => None,
        (Some(true), "") => Some(Ty::INT),
        (Some(true), "l") => Some(Ty::LONG),
        (Some(true), "ll") => Some(Ty::LLONG),
        (Some(false), "") => Some(Ty::UINT),
        (Some(false), "l") => Some(Ty::ULONG),
        (Some(false), "ll") => Some(Ty::ULLONG),
        _ => return None,
    };
    Some((op, ty))
}
