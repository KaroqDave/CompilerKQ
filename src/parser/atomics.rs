//! The `__atomic_*` and older `__sync_*` builtins. Each one works on a
//! naturally aligned scalar of 1 to 8 bytes, which x86-64 can update with a
//! single locked instruction or a compare-exchange loop.

use super::*;
use crate::ast::{AtomicOp, BitOp};

// The values that __ATOMIC_* expand to.
const RELAXED: u8 = 0;
const CONSUME: u8 = 1;
const ACQUIRE: u8 = 2;
const RELEASE: u8 = 3;
const ACQ_REL: u8 = 4;
const SEQ_CST: u8 = 5;

/// What a memory order is for. Some orders make no sense for a pure load
/// or a pure store.
#[derive(Clone, Copy, PartialEq)]
enum Access {
    Load,
    Store,
    Update,
}

/// An operand that points to an atomic object.
struct Object {
    address: ParsedExpr,
    pointer: Ty,
    ty: Ty,
    width: Width,
}

impl Parser<'_, '_> {
    pub(super) fn atomic_builtin(
        &mut self,
        ast: &mut Ast,
        token: Token,
    ) -> Result<ParsedExpr, Error> {
        let bottom = self.pending_stmts.len();
        let value = self.ordered_builtin(ast, token)?;
        if self.pending_stmts.len() == bottom {
            return Ok(value);
        }
        // Still evaluate orders that are not constant.
        let list = ast.add_stmt_list(&self.pending_stmts[bottom..]);
        self.pending_stmts.truncate(bottom);
        self.node(
            ast,
            Expr::Sequence(list, value.id),
            value.ty,
            value.height + 1,
        )
    }

    fn ordered_builtin(&mut self, ast: &mut Ast, token: Token) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        let name = self.text(token);
        self.bump()?;
        match name {
            "__atomic_thread_fence" | "__atomic_signal_fence" => {
                let order = self.last_order(ast, Access::Update)?;
                return self.fence(ast, name == "__atomic_thread_fence" && order == SEQ_CST);
            }
            "__atomic_always_lock_free" | "__atomic_is_lock_free" => {
                return self.lock_free(ast, name == "__atomic_is_lock_free");
            }
            "__atomic_test_and_set" | "__atomic_clear" => return self.atomic_flag(ast, name),
            _ => {}
        }
        // The forms without _n pass every value by address. They also
        // work for floating-point objects.
        let generic = matches!(
            name,
            "__atomic_load" | "__atomic_store" | "__atomic_exchange" | "__atomic_compare_exchange"
        );
        let object = self.atomic_object(ast, generic)?;
        let (address, ty, width) = (object.address, object.ty, object.width);
        self.expect(Comma, "','")?;
        match name {
            "__atomic_load_n" => {
                self.last_order(ast, Access::Load)?;
                let load = Expr::AtomicLoad(address.id, width);
                return self.node(ast, load, ty, address.height + 1);
            }
            "__atomic_load" => {
                let result = self.value_address(ast, &object, true)?;
                self.expect(Comma, "','")?;
                self.last_order(ast, Access::Load)?;
                let load = Expr::AtomicLoad(address.id, width);
                let value = self.node(ast, load, ty, address.height + 1)?;
                return self.store_result(ast, result, value, width);
            }
            "__atomic_compare_exchange_n" | "__atomic_compare_exchange" => {
                return self.compare_exchange(ast, object, generic);
            }
            _ => {}
        }
        let value = if generic {
            self.pointed_value(ast, &object)?
        } else {
            self.operand(ast, ty)?
        };
        self.expect(Comma, "','")?;
        let (op, result) = match name {
            "__atomic_store_n" | "__atomic_store" => {
                let seq_cst = self.last_order(ast, Access::Store)? == SEQ_CST;
                (AtomicOp::Store { seq_cst }, Ty::VOID)
            }
            "__atomic_exchange" => {
                let result = self.value_address(ast, &object, true)?;
                self.expect(Comma, "','")?;
                self.last_order(ast, Access::Update)?;
                let old = self.update(ast, AtomicOp::Exchange, object, value, ty)?;
                return self.store_result(ast, result, old, width);
            }
            "__atomic_exchange_n" => {
                self.last_order(ast, Access::Update)?;
                (AtomicOp::Exchange, ty)
            }
            _ => {
                let op = name
                    .strip_prefix("__atomic_")
                    .and_then(|name| match name.strip_prefix("fetch_") {
                        Some(op) => fetch_op(op, false),
                        None => fetch_op(name.strip_suffix("_fetch")?, true),
                    })
                    .ok_or_else(|| unsupported(token.start, name))?;
                self.check_arithmetic(&object, token.start)?;
                self.last_order(ast, Access::Update)?;
                (op, ty)
            }
        };
        self.update(ast, op, object, value, result)
    }

    /// The older builtins are full barriers and take no memory order.
    pub(super) fn sync_builtin(
        &mut self,
        ast: &mut Ast,
        token: Token,
    ) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        let name = self.text(token);
        self.bump()?;
        if name == "__sync_synchronize" {
            self.expect(RParen, "')'")?;
            return self.fence(ast, true);
        }
        let object = self.atomic_object(ast, false)?;
        let ty = object.ty;
        if name == "__sync_lock_release" {
            self.expect(RParen, "')'")?;
            let zero = self.node(ast, Expr::Int(0), ty, 0)?;
            let op = AtomicOp::Store { seq_cst: false };
            return self.update(ast, op, object, zero, Ty::VOID);
        }
        self.expect(Comma, "','")?;
        let value = self.operand(ast, ty)?;
        let success = name == "__sync_bool_compare_and_swap";
        if success || name == "__sync_val_compare_and_swap" {
            self.expect(Comma, "','")?;
            let desired = self.operand(ast, ty)?;
            self.expect(RParen, "')'")?;
            return self.node(
                ast,
                Expr::CompareSwap {
                    address: object.address.id,
                    old: value.id,
                    new: desired.id,
                    width: object.width,
                    success,
                },
                if success { Ty::BOOL } else { ty },
                1 + object.address.height.max(value.height).max(desired.height),
            );
        }
        let op = if name == "__sync_lock_test_and_set" {
            AtomicOp::Exchange
        } else {
            let op = name
                .strip_prefix("__sync_")
                .and_then(|name| match name.strip_prefix("fetch_and_") {
                    Some(op) => fetch_op(op, false),
                    None => fetch_op(name.strip_suffix("_and_fetch")?, true),
                })
                .ok_or_else(|| unsupported(token.start, name))?;
            self.check_arithmetic(&object, token.start)?;
            op
        };
        self.expect(RParen, "')'")?;
        self.update(ast, op, object, value, ty)
    }

    // Operators on _Atomic objects

    /// An assignment to an `_Atomic` object, which is sequentially
    /// consistent (C11 6.5.16). The right operand was already decayed.
    pub(super) fn atomic_assignment(
        &mut self,
        ast: &mut Ast,
        left: ParsedExpr,
        op: Option<BinaryOp>,
        right: ParsedExpr,
        pos: u32,
    ) -> Result<ParsedExpr, Error> {
        let object = self.atomic_place(ast, left, pos)?;
        let ty = object.ty;
        let Some(op) = op else {
            let value = self.convert(ast, ty, right, pos)?;
            return self.update(ast, AtomicOp::Assign, object, value, ty);
        };
        let bits = |op| AtomicOp::Bits { op, updated: true };
        let atomic = match op {
            BinaryOp::Add => AtomicOp::AddFetch,
            BinaryOp::Sub => AtomicOp::SubFetch,
            BinaryOp::BitAnd => bits(BitOp::And),
            BinaryOp::BitOr => bits(BitOp::Or),
            BinaryOp::BitXor => bits(BitOp::Xor),
            _ => return Err(atomic_operator(pos)),
        };
        let value = match self.types[ty].kind {
            Kind::Pointer(element)
                if right.ty.integer() && matches!(op, BinaryOp::Add | BinaryOp::Sub) =>
            {
                let mut offset = right;
                let stride = self.pointer_offset(ast, element, &mut offset, pos)?;
                let stride = ast.add_expr(Expr::Number(stride.into(), Width::Long));
                let bytes = Expr::Binary(BinaryOp::Mul, offset.id, stride, Width::Long);
                self.node(ast, bytes, Ty::LONG, offset.height + 1)?
            }
            // These operations give the same bits in the object's own type
            // as in the wider common type of both operands.
            _ if ty.integer() && ty != Ty::BOOL && right.ty.integer() => {
                self.convert(ast, ty, right, pos)?
            }
            _ => return Err(atomic_operator(pos)),
        };
        self.update(ast, atomic, object, value, ty)
    }

    pub(super) fn atomic_increment(
        &mut self,
        ast: &mut Ast,
        operand: ParsedExpr,
        op: Token,
        postfix: bool,
    ) -> Result<ParsedExpr, Error> {
        let object = self.atomic_place(ast, operand, op.start)?;
        let ty = object.ty;
        let step = match self.types[ty].kind {
            Kind::Pointer(element) if element.unqualified() == Ty::VOID => 1,
            Kind::Pointer(element) if !matches!(self.types[element].kind, Kind::Vla(..)) => {
                self.types[element].stride(op.start)?
            }
            _ if ty.integer() && ty != Ty::BOOL => 1,
            _ => return Err(atomic_operator(op.start)),
        };
        let atomic = match (op.kind == TokenKind::PlusPlus, postfix) {
            (true, true) => AtomicOp::FetchAdd,
            (true, false) => AtomicOp::AddFetch,
            (false, true) => AtomicOp::FetchSub,
            (false, false) => AtomicOp::SubFetch,
        };
        let step = self.node(ast, Expr::Number(step.into(), object.width), ty, 0)?;
        self.update(ast, atomic, object, step, ty)
    }

    fn atomic_place(
        &mut self,
        ast: &mut Ast,
        place: ParsedExpr,
        pos: u32,
    ) -> Result<Object, Error> {
        let ty = self.types.plain(place.ty);
        let width = self.types[ty].width();
        if matches!(width, Width::Block(_)) {
            return Err(Error::at(pos, "cannot assign to an atomic record"));
        }
        let pointer = self.types.pointer(ty);
        let address = self.node(ast, Expr::Address(place.id), pointer, 1 + place.height)?;
        Ok(Object {
            address,
            pointer,
            ty,
            width,
        })
    }

    fn atomic_object(&mut self, ast: &mut Ast, floating: bool) -> Result<Object, Error> {
        let pos = self.tok.start;
        let address = self.assignment(ast)?;
        let pointer = self.types.decay(address.ty);
        if let Kind::Pointer(target) = self.types[pointer].kind {
            let ty = self.types.plain(target);
            let layout = self.types[ty];
            let scalar = matches!(layout.kind, Kind::Scalar(_) | Kind::Pointer(_));
            if scalar && matches!(layout.size, 1 | 2 | 4 | 8) && (floating || !ty.floating()) {
                return Ok(Object {
                    address,
                    pointer: self.types.pointer(ty),
                    ty,
                    width: layout.width(),
                });
            }
        }
        Err(Error::at(
            pos,
            if floating {
                "expected a pointer to a scalar of 1, 2, 4 or 8 bytes"
            } else {
                "expected a pointer to an integer or a pointer"
            },
        ))
    }

    // gcc treats a pointer as an integer here, without scaling by the
    // element size. Code that expects scaling would be silently wrong.
    fn check_arithmetic(&self, object: &Object, pos: u32) -> Result<(), Error> {
        if object.ty.integer() && object.ty != Ty::BOOL {
            return Ok(());
        }
        Err(Error::at(
            pos,
            "atomic arithmetic requires a pointer to an integer",
        ))
    }

    fn operand(&mut self, ast: &mut Ast, ty: Ty) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        let value = self.assignment(ast)?;
        self.convert(ast, ty, value, pos)
    }

    /// The address of a plain object of the same type as the atomic one.
    fn value_address(
        &mut self,
        ast: &mut Ast,
        object: &Object,
        written: bool,
    ) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        let address = self.assignment(ast)?;
        let pointer = self.types.decay(address.ty);
        if let Kind::Pointer(target) = self.types[pointer].kind {
            if written && target.quals().contains(Quals::CONST) {
                return Err(Error::at(pos, "cannot modify a const object"));
            }
        }
        if !self.types.similar(pointer, object.pointer) {
            return Err(Error::at(
                pos,
                "expected a pointer matching the atomic type",
            ));
        }
        Ok(address)
    }

    fn pointed_value(&mut self, ast: &mut Ast, object: &Object) -> Result<ParsedExpr, Error> {
        let address = self.value_address(ast, object, false)?;
        self.node(
            ast,
            Expr::Deref(address.id, object.width),
            object.ty,
            address.height + 1,
        )
    }

    fn store_result(
        &self,
        ast: &mut Ast,
        address: ParsedExpr,
        value: ParsedExpr,
        width: Width,
    ) -> Result<ParsedExpr, Error> {
        let target = ast.add_expr(Expr::Deref(address.id, width));
        self.node(
            ast,
            Expr::Assign(target, value.id, width),
            Ty::VOID,
            2 + address.height.max(value.height),
        )
    }

    fn update(
        &self,
        ast: &mut Ast,
        op: AtomicOp,
        object: Object,
        value: ParsedExpr,
        result: Ty,
    ) -> Result<ParsedExpr, Error> {
        self.node(
            ast,
            Expr::AtomicUpdate(op, object.address.id, value.id, object.width),
            result,
            1 + object.address.height.max(value.height),
        )
    }

    fn compare_exchange(
        &mut self,
        ast: &mut Ast,
        object: Object,
        generic: bool,
    ) -> Result<ParsedExpr, Error> {
        use TokenKind::*;
        let expected = self.value_address(ast, &object, true)?;
        self.expect(Comma, "','")?;
        let desired = if generic {
            self.pointed_value(ast, &object)?
        } else {
            self.operand(ast, object.ty)?
        };
        self.expect(Comma, "','")?;
        // A strong exchange also satisfies a weak request. Require a
        // constant so that discarding this operand loses no effects.
        let pos = self.tok.start;
        let weak = self.assignment(ast)?;
        if constants::integer(ast, weak.id).is_none() {
            return Err(Error::at(pos, "expected a constant weak flag"));
        }
        self.expect(Comma, "','")?;
        let success = self.order(ast, Access::Update)?;
        self.expect(Comma, "','")?;
        let pos = self.tok.start;
        let failure = self.last_order(ast, Access::Load)?;
        if failure == SEQ_CST && success != SEQ_CST {
            return Err(Error::at(pos, "failure memory order exceeds success order"));
        }
        self.node(
            ast,
            Expr::CompareExchange(object.address.id, expected.id, desired.id, object.width),
            Ty::BOOL,
            1 + object
                .address
                .height
                .max(expected.height)
                .max(desired.height),
        )
    }

    // A flag is a single byte, whatever type the pointer has.
    fn atomic_flag(&mut self, ast: &mut Ast, name: &str) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        let address = self.assignment(ast)?;
        let pointer = self.types.decay(address.ty);
        if !matches!(self.types[pointer].kind, Kind::Pointer(_)) {
            return Err(Error::at(pos, "expected a pointer"));
        }
        self.expect(TokenKind::Comma, "','")?;
        let object = Object {
            address,
            pointer,
            ty: Ty::BOOL,
            width: Width::Bool,
        };
        if name == "__atomic_clear" {
            let seq_cst = self.last_order(ast, Access::Store)? == SEQ_CST;
            let zero = self.node(ast, Expr::Int(0), Ty::INT, 0)?;
            return self.update(ast, AtomicOp::Store { seq_cst }, object, zero, Ty::VOID);
        }
        self.last_order(ast, Access::Update)?;
        let one = self.node(ast, Expr::Int(1), Ty::INT, 0)?;
        self.update(ast, AtomicOp::Exchange, object, one, Ty::BOOL)
    }

    fn fence(&mut self, ast: &mut Ast, barrier: bool) -> Result<ParsedExpr, Error> {
        // kqcc emits loads and stores in order, and x86-64 only lets a load
        // pass an earlier store. Weaker fences need no instruction.
        let expr = if barrier { Expr::Fence } else { Expr::Int(0) };
        self.node(ast, expr, Ty::VOID, 0)
    }

    fn lock_free(&mut self, ast: &mut Ast, runtime: bool) -> Result<ParsedExpr, Error> {
        let pos = self.tok.start;
        let size = self.assignment(ast)?;
        let size = constants::integer(ast, size.id).filter(|_| size.ty.integer());
        self.expect(TokenKind::Comma, "','")?;
        // Like gcc, assume the usual alignment for the object's size and
        // do not evaluate the address.
        self.assignment(ast)?;
        self.expect(TokenKind::RParen, "')'")?;
        let free = match size {
            Some(1 | 2 | 4 | 8) => 1,
            // For any other size the answer comes from libatomic.
            Some(_) if !runtime => 0,
            _ => return Err(Error::at(pos, "expected a constant size of 1, 2, 4 or 8")),
        };
        self.node(ast, Expr::Int(free), Ty::BOOL, 0)
    }

    fn last_order(&mut self, ast: &mut Ast, access: Access) -> Result<u8, Error> {
        let order = self.order(ast, access)?;
        self.expect(TokenKind::RParen, "')'")?;
        Ok(order)
    }

    fn order(&mut self, ast: &mut Ast, access: Access) -> Result<u8, Error> {
        let pos = self.tok.start;
        let order = self.assignment(ast)?;
        let constant = constants::integer(ast, order.id);
        if constant.is_none() && self.types.decay(order.ty).integer() {
            // Like gcc, use the strongest order for one only known at run
            // time. Any valid order permits that.
            self.pending_stmts.push(ast.add_stmt(Stmt::Expr(order.id)));
            return Ok(SEQ_CST);
        }
        let value = constant
            .and_then(|n| u8::try_from(n).ok())
            .filter(|&n| n <= SEQ_CST)
            .ok_or_else(|| Error::at(pos, "expected an __ATOMIC_* memory order"))?;
        let valid = match access {
            Access::Load => !matches!(value, RELEASE | ACQ_REL),
            Access::Store => matches!(value, RELAXED | RELEASE | SEQ_CST),
            Access::Update => true,
        };
        if !valid {
            let order = match value {
                CONSUME => "__ATOMIC_CONSUME",
                ACQUIRE => "__ATOMIC_ACQUIRE",
                RELEASE => "__ATOMIC_RELEASE",
                _ => "__ATOMIC_ACQ_REL",
            };
            let access = if access == Access::Store {
                "store"
            } else {
                "load"
            };
            return Err(Error::at(
                pos,
                format!("{order} is not a valid memory order for a {access}"),
            ));
        }
        Ok(value)
    }
}

fn fetch_op(name: &str, updated: bool) -> Option<AtomicOp> {
    let bits = |op| AtomicOp::Bits { op, updated };
    Some(match (name, updated) {
        ("add", false) => AtomicOp::FetchAdd,
        ("add", true) => AtomicOp::AddFetch,
        ("sub", false) => AtomicOp::FetchSub,
        ("sub", true) => AtomicOp::SubFetch,
        ("and", _) => bits(BitOp::And),
        ("or", _) => bits(BitOp::Or),
        ("xor", _) => bits(BitOp::Xor),
        ("nand", _) => bits(BitOp::Nand),
        _ => return None,
    })
}

fn atomic_operator(pos: u32) -> Error {
    Error::at(pos, "this operation on an atomic object is not supported")
}

fn unsupported(pos: u32, name: &str) -> Error {
    Error::at(pos, format!("unsupported atomic operation '{name}'"))
}
