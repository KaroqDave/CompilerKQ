//! Find out whether control can reach the end of a function.

use super::*;

struct Flow<'f> {
    ast: &'f Ast,
    noreturn: &'f dyn Fn(FuncId) -> bool,
    // Labels that a reachable jump or switch leads to.
    targets: Vec<bool>,
    changed: bool,
    breaks: bool,
    continues: bool,
}

pub(super) fn reaches_end(ast: &Ast, body: StmtList, noreturn: &dyn Fn(FuncId) -> bool) -> bool {
    let mut flow = Flow {
        ast,
        noreturn,
        targets: vec![false; ast.label_count as usize],
        changed: false,
        breaks: false,
        continues: false,
    };
    // A backward goto can make earlier code reachable.
    loop {
        flow.changed = false;
        let end = flow.list(body, true);
        if !flow.changed {
            return end;
        }
    }
}

impl Flow<'_> {
    fn list(&mut self, list: StmtList, mut reached: bool) -> bool {
        let ast = self.ast;
        for &stmt in ast.stmt_list(list) {
            reached = self.stmt(stmt, reached);
        }
        reached
    }

    fn jump(&mut self, label: u32, reached: bool) {
        let target = &mut self.targets[label as usize];
        if reached && !*target {
            *target = true;
            self.changed = true;
        }
    }

    fn loops(&mut self, body: StmtId, cond: Option<ExprId>, reached: bool, first: bool) -> bool {
        let constant = match cond {
            Some(cond) => constants::integer(self.ast, cond).map(|n| n != 0),
            None => Some(true),
        };
        let returns = cond.is_none_or(|cond| self.expr(cond));
        let outer = (self.breaks, self.continues);
        (self.breaks, self.continues) = (false, false);
        let enter = if first {
            reached
        } else {
            reached && returns && constant != Some(false)
        };
        let end = self.stmt(body, enter);
        let tested = end || self.continues || reached && !first;
        let breaks = self.breaks;
        (self.breaks, self.continues) = outer;
        breaks || tested && returns && constant != Some(true)
    }

    fn stmt(&mut self, id: StmtId, reached: bool) -> bool {
        match self.ast.stmt(id) {
            Stmt::Empty | Stmt::Zero(..) | Stmt::Allocate { .. } | Stmt::Restore(_) => reached,
            Stmt::ArraySize { count, .. } => reached && self.expr(count),
            Stmt::Expr(expr) => reached && self.expr(expr),
            Stmt::Return(_) => false,
            Stmt::Block(list) => self.list(list, reached),
            Stmt::If(cond, then, otherwise) => {
                let constant = constants::integer(self.ast, cond);
                let reached = reached && self.expr(cond);
                let a = self.stmt(then, reached && constant != Some(0));
                let other = reached && constant.is_none_or(|n| n == 0);
                let b = match otherwise {
                    Some(otherwise) => self.stmt(otherwise, other),
                    None => other,
                };
                a || b
            }
            Stmt::While(cond, body) => self.loops(body, Some(cond), reached, false),
            Stmt::DoWhile(body, cond) => self.loops(body, Some(cond), reached, true),
            Stmt::For {
                init, cond, body, ..
            } => {
                let reached = init.map_or(reached, |init| self.stmt(init, reached));
                self.loops(body, cond, reached, false)
            }
            Stmt::Switch {
                value,
                body,
                cases,
                default,
            } => {
                let reached = reached && self.expr(value);
                let mut next = cases;
                while let Some(index) = next {
                    let case = &self.ast.cases[index as usize];
                    next = case.next;
                    self.jump(case.label, reached);
                }
                if let Some(label) = default {
                    self.jump(label, reached);
                }
                let outer = std::mem::replace(&mut self.breaks, false);
                let end = self.stmt(body, false);
                let breaks = std::mem::replace(&mut self.breaks, outer);
                end || breaks || reached && default.is_none()
            }
            Stmt::Label(label, stmt) => {
                let reached = reached || self.targets[label as usize];
                self.stmt(stmt, reached)
            }
            Stmt::Goto(label) => {
                self.jump(label, reached);
                false
            }
            Stmt::Break => {
                self.breaks |= reached;
                false
            }
            Stmt::Continue => {
                self.continues |= reached;
                false
            }
        }
    }

    // Whether evaluating the expression can finish.
    fn expr(&mut self, id: ExprId) -> bool {
        let ast = self.ast;
        match ast.expr(id) {
            Expr::Call(callee, args, ..) => {
                !matches!(ast.expr(callee), Expr::Function(id) if (self.noreturn)(id))
                    && self.expr(callee)
                    && ast.expr_list(args).iter().all(|arg| self.expr(arg.id))
            }
            Expr::Conditional(cond, a, b) => self.expr(cond) && (self.expr(a) || self.expr(b)),
            Expr::LogicalAnd(a, _) | Expr::LogicalOr(a, _) => self.expr(a),
            Expr::Comma(a, b)
            | Expr::Binary(_, a, b, _)
            | Expr::Assign(a, b, _)
            | Expr::AssignOp(_, a, b, _) => self.expr(a) && self.expr(b),
            Expr::Deref(a, _) | Expr::Cast(a, ..) | Expr::Unary(_, a, _) => self.expr(a),
            Expr::Sequence(list, value) => self.list(list, true) && self.expr(value),
            _ => true,
        }
    }
}
