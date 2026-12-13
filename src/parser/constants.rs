//! Fixed array bounds and static scalar initializers. Object addresses stay
//! symbolic until the ELF writer knows the size of the code and data.

use super::*;

pub(super) fn integer(ast: &Ast, id: ExprId) -> Option<i32> {
    use BinaryOp::*;
    match ast.expr(id) {
        Expr::Int(n) => Some(n),
        Expr::Narrow(arg) => Some(integer(ast, arg)? as i8 as i32),
        Expr::Unary(op, arg) => {
            let n = integer(ast, arg)?;
            match op {
                UnaryOp::Negate => n.checked_neg(),
                UnaryOp::Plus => Some(n),
                UnaryOp::BitNot => Some(!n),
                UnaryOp::LogicalNot => Some(i32::from(n == 0)),
            }
        }
        Expr::LogicalAnd(a, b) => Some(i32::from(integer(ast, a)? != 0 && integer(ast, b)? != 0)),
        Expr::LogicalOr(a, b) => Some(i32::from(integer(ast, a)? != 0 || integer(ast, b)? != 0)),
        Expr::Conditional(cond, a, b) => integer(ast, if integer(ast, cond)? != 0 { a } else { b }),
        Expr::Binary(op, left, right) => {
            let a = integer(ast, left)?;
            let b = integer(ast, right)?;
            match op {
                Add => a.checked_add(b),
                Sub => a.checked_sub(b),
                Mul => a.checked_mul(b),
                Div => a.checked_div(b),
                Rem => a.checked_rem(b),
                Shl if a >= 0 => a.checked_shl(b as u32).filter(|&v| v >= 0 && (v >> b) == a),
                Shr => a.checked_shr(b as u32),
                BitAnd => Some(a & b),
                BitOr => Some(a | b),
                BitXor => Some(a ^ b),
                Eq => Some(i32::from(a == b)),
                Ne => Some(i32::from(a != b)),
                Lt => Some(i32::from(a < b)),
                Le => Some(i32::from(a <= b)),
                Gt => Some(i32::from(a > b)),
                Ge => Some(i32::from(a >= b)),
                _ => None,
            }
        }
        _ => None,
    }
}

fn address(ast: &Ast, id: ExprId) -> Option<(DataRef, i64)> {
    match ast.expr(id) {
        Expr::Address(target) => match ast.expr(target) {
            Expr::Global(data, _) => Some((data, 0)),
            Expr::Deref(pointer, _) => address(ast, pointer),
            _ => None,
        },
        Expr::Global(data, Width::Block(_)) => Some((data, 0)),
        Expr::Deref(pointer, Width::Block(_)) => address(ast, pointer),
        Expr::Binary(op @ (BinaryOp::PtrAdd(size) | BinaryOp::PtrSub(size)), base, offset) => {
            let (data, prior) = address(ast, base)?;
            let delta = i64::from(integer(ast, offset)?) * i64::from(size);
            let delta = if matches!(op, BinaryOp::PtrSub(_)) {
                -delta
            } else {
                delta
            };
            Some((data, prior.checked_add(delta)?))
        }
        Expr::Conditional(cond, a, b) => address(ast, if integer(ast, cond)? != 0 { a } else { b }),
        _ => None,
    }
}

pub(super) fn initialize(
    ast: &Ast,
    data: &mut Data,
    offset: u32,
    width: Width,
    id: ExprId,
    pos: u32,
) -> Result<(), Error> {
    let invalid = || Error::at(pos, "global initializer must be a constant");
    let start = offset as usize;
    match width {
        Width::Int => data.bytes[start..start + 4]
            .copy_from_slice(&integer(ast, id).ok_or_else(invalid)?.to_le_bytes()),
        Width::Char => data.bytes[start] = integer(ast, id).ok_or_else(invalid)? as u8,
        Width::Pointer => {
            if integer(ast, id) != Some(0) {
                let (target, addend) = address(ast, id).ok_or_else(invalid)?;
                data.pointers.push((offset, target, addend));
            }
        }
        Width::Block(_) => unreachable!("aggregate initializers handled by declaration"),
    }
    Ok(())
}
