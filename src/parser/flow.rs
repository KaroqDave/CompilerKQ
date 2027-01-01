//! Find out whether control can reach the end of a function.

use super::*;

struct Flow<'f> {
    ast: &'f Ast,
    // Whether a call of the function never returns, or one of a pointer.
    noreturn: &'f dyn Fn(Option<FuncId>) -> bool,
    // Labels that a reachable jump or switch leads to.
    targets: Vec<bool>,
    changed: bool,
    breaks: bool,
    continues: bool,
}

pub(super) fn reaches_end(
    ast: &Ast,
    body: StmtList,
    noreturn: &dyn Fn(Option<FuncId>) -> bool,
) -> bool {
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
        let (holds, fails) = cond.map_or((true, false), |cond| self.outcomes(cond));
        let outer = (self.breaks, self.continues);
        (self.breaks, self.continues) = (false, false);
        let end = self.stmt(body, reached && (first || holds));
        let tested = end || self.continues || reached && !first;
        let breaks = self.breaks;
        (self.breaks, self.continues) = outer;
        breaks || tested && fails
    }

    fn stmt(&mut self, id: StmtId, reached: bool) -> bool {
        match self.ast.stmt(id) {
            Stmt::Empty | Stmt::Zero(..) | Stmt::Allocate { .. } | Stmt::Restore(_) => reached,
            Stmt::ArraySize { count, .. } => reached && self.expr(count),
            Stmt::Expr(expr) => reached && self.expr(expr),
            Stmt::Return(_) => false,
            Stmt::Block(list) => self.list(list, reached),
            Stmt::If(cond, then, otherwise) => {
                let (holds, fails) = self.outcomes(cond);
                let a = self.stmt(then, reached && holds);
                let other = reached && fails;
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
                // Programs select code by the size of a type this way.
                let constant = constants::integer(self.ast, value);
                let mut default_reached = reached;
                let mut next = cases;
                while let Some(index) = next {
                    let case = &self.ast.cases[index as usize];
                    next = case.next;
                    let taken = constant.map(|n| {
                        let distance = (n as u64).wrapping_sub(case.value);
                        let mask = if case.wide { u64::MAX } else { u32::MAX.into() };
                        distance & mask <= case.span
                    });
                    self.jump(case.label, reached && taken != Some(false));
                    default_reached &= taken != Some(true);
                }
                if let Some(label) = default {
                    self.jump(label, default_reached);
                }
                let outer = std::mem::replace(&mut self.breaks, false);
                let end = self.stmt(body, false);
                let breaks = std::mem::replace(&mut self.breaks, outer);
                end || breaks || default_reached && default.is_none()
            }
            Stmt::Label(label, stmt) => {
                let reached = reached || self.targets[label as usize];
                self.stmt(stmt, reached)
            }
            Stmt::Goto(label) => {
                self.jump(label, reached);
                false
            }
            Stmt::GotoAddress(target) => {
                // Any label whose address the function takes.
                let reached = reached && self.expr(target);
                for &(_, label) in &self.ast.label_references {
                    self.jump(label, reached);
                }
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

    // Whether a condition can hold, and whether it can fail. Neither is
    // possible if evaluating it never finishes, as in `n || (exit(1), 0)`.
    fn outcomes(&mut self, id: ExprId) -> (bool, bool) {
        let ast = self.ast;
        if let Some(holds) = constants::truth(ast, id) {
            return (holds, !holds);
        }
        match ast.expr(id) {
            Expr::LogicalAnd(a, b) => {
                let (a, b) = (self.outcomes(a), self.outcomes(b));
                (a.0 && b.0, a.1 || a.0 && b.1)
            }
            Expr::LogicalOr(a, b) => {
                let (a, b) = (self.outcomes(a), self.outcomes(b));
                (a.0 || a.1 && b.0, a.1 && b.1)
            }
            Expr::Conditional(cond, a, b) => {
                let (holds, fails) = self.outcomes(cond);
                let (a, b) = (self.outcomes(a), self.outcomes(b));
                (holds && a.0 || fails && b.0, holds && a.1 || fails && b.1)
            }
            Expr::Unary(UnaryOp::LogicalNot, a, _) => {
                let (holds, fails) = self.outcomes(a);
                (fails, holds)
            }
            Expr::Comma(a, b) => match self.expr(a) {
                true => self.outcomes(b),
                false => (false, false),
            },
            _ => {
                let finishes = self.expr(id);
                (finishes, finishes)
            }
        }
    }

    // Whether evaluating the expression can finish.
    fn expr(&mut self, id: ExprId) -> bool {
        let ast = self.ast;
        match ast.expr(id) {
            Expr::Call(callee, args, ..) => {
                let function = match ast.expr(callee) {
                    Expr::Function(id) => Some(id),
                    _ => None,
                };
                !(self.noreturn)(function)
                    && self.expr(callee)
                    && ast.expr_list(args).iter().all(|arg| self.expr(arg.id))
            }
            Expr::Conditional(..) | Expr::LogicalAnd(..) | Expr::LogicalOr(..) => {
                let (holds, fails) = self.outcomes(id);
                holds || fails
            }
            Expr::Comma(a, b)
            | Expr::Binary(_, a, b, _)
            | Expr::Assign(a, b, _)
            | Expr::AssignOp(_, a, b, _) => self.expr(a) && self.expr(b),
            Expr::Deref(a, _) | Expr::Cast(a, ..) | Expr::Unary(_, a, _) => self.expr(a),
            Expr::Trap => false,
            Expr::Sequence(list, value) => self.list(list, true) && self.expr(value),
            _ => true,
        }
    }
}
