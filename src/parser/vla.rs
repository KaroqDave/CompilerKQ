//! Runtime array bounds and the lifetimes of variably modified declarations.

use super::*;

#[derive(Default)]
pub(super) struct Vlas<'a> {
    pub active: usize,
    pub break_to: usize,
    pub continue_to: usize,
    // A goto can outlive the parser scope it came from. Keep the chain of
    // declarations until all labels are defined. Index zero is the root.
    declarations: Vec<(usize, Option<Slot>)>,
    jumps: Vec<(&'a str, u32, usize, StmtId)>,
    // Position of the first computed goto.
    pub computed: Option<u32>,
}

impl Vlas<'_> {
    pub fn clear(&mut self) {
        self.declarations.clear();
        self.jumps.clear();
        self.active = 0;
        self.computed = None;
    }

    pub fn enter(&mut self, saved: Option<Slot>) {
        self.declarations.push((self.active, saved));
        self.active = self.declarations.len();
    }

    // Only the oldest discarded allocation needs its stack pointer restored.
    fn restore(&self, mut from: usize, to: usize, pos: u32) -> Result<Option<Slot>, Error> {
        let mut saved = None;
        while from > to {
            let (parent, slot) = self.declarations[from - 1];
            saved = slot.or(saved);
            from = parent;
        }
        if from != to {
            return Err(Error::at(
                pos,
                "goto enters the scope of a variable length array",
            ));
        }
        Ok(saved)
    }
}

impl<'a> Parser<'a, '_> {
    pub(super) fn vla_goto(&mut self, ast: &mut Ast, name: Token, label: u32) -> Stmt {
        let restore = ast.add_stmt(Stmt::Empty);
        self.vlas
            .jumps
            .push((self.text(name), name.start, self.vlas.active, restore));
        let jump = ast.add_stmt(Stmt::Goto(label));
        Stmt::Block(ast.add_stmt_list(&[restore, jump]))
    }

    pub(super) fn resolve_vla_jumps(&self, ast: &mut Ast) -> Result<(), Error> {
        // How far to restore the stack depends on the label.
        if let Some(pos) = self
            .vlas
            .computed
            .filter(|_| !self.vlas.declarations.is_empty())
        {
            return Err(Error::at(
                pos,
                "computed goto in a function with a variable length array",
            ));
        }
        for &(name, pos, from, stmt) in &self.vlas.jumps {
            if let Some(slot) = self.vlas.restore(from, self.labels[name].vla, pos)? {
                ast.replace_stmt(stmt, Stmt::Restore(slot));
            }
        }
        Ok(())
    }

    pub(super) fn exit_vla_scope(
        &self,
        ast: &mut Ast,
        stmt: Stmt,
        target: usize,
        jump: bool,
    ) -> Stmt {
        let Some(slot) = self
            .vlas
            .restore(self.vlas.active, target, 0)
            .expect("enclosing scope")
        else {
            return stmt;
        };
        let restore = ast.add_stmt(Stmt::Restore(slot));
        let body = ast.add_stmt(stmt);
        let items = if jump {
            [restore, body]
        } else {
            [body, restore]
        };
        Stmt::Block(ast.add_stmt_list(&items))
    }

    pub(super) fn runtime_array(
        &mut self,
        ast: &mut Ast,
        element: Ty,
        count: ExprId,
        pos: u32,
    ) -> Result<Ty, Error> {
        if self.types.flexible(element) {
            return Err(Error::at(
                pos,
                "array element contains a flexible array member",
            ));
        }
        let layout = self.types[element];
        let stride = ast.add_expr(match layout.kind {
            Kind::Vla(_, slot) => Expr::Local(slot, Width::ULong),
            _ => Expr::Number(layout.stride(pos)?.into(), Width::ULong),
        });
        let size = self.reserve(8, 8, pos)?;
        self.pending_stmts.push(ast.add_stmt(Stmt::ArraySize {
            count,
            stride,
            size,
        }));
        Ok(self.types.vla(element, size))
    }

    pub(super) fn allocate_vla(
        &mut self,
        ast: &mut Ast,
        token: Token,
        ty: Ty,
        size: Slot,
    ) -> Result<(), Error> {
        if self.tok.kind == TokenKind::Assign {
            return Err(Error::at(
                self.tok.start,
                "cannot initialize a variable length array",
            ));
        }
        if self.types[ty].align > 16 {
            return Err(Error::at(
                token.start,
                "stack alignment above 16 is not supported",
            ));
        }
        let address = self.reserve(16, 8, token.start)?;
        self.add_local(token, address, ty)?;
        self.vlas.enter(Some(address + 8));
        self.pending_stmts
            .push(ast.add_stmt(Stmt::Allocate { size, address }));
        Ok(())
    }
}
