//! Warnings about code that is valid but probably not what the author
//! meant. Without any enabled, the parser has no `Lints` and skips all this.
//! What the parser calls while it reads is marked cold, which keeps the code
//! out of its way.

use super::*;
use crate::preprocess::{Format, Hint};
use crate::warnings::Flag;

#[derive(Default)]
pub(super) struct Lints<'a> {
    /// One entry for each of the parser's locals.
    locals: Vec<Use>,
    /// File-scope names that something refers to.
    names: HashSet<&'a str>,
    statics: Vec<Static<'a>>,
    static_names: HashMap<&'a str, usize>,
    attributes: HashMap<&'a str, Attributes>,
    /// Where the current declaration starts, if no declarator was read yet.
    start: Option<u32>,
    /// An attribute before the first declarator applies to all of them.
    all_unused: bool,
    unused: bool,
    /// Where the parameter lists of the declarator are. Attributes in them
    /// are not about the function.
    parameters: Option<(u32, u32)>,
    /// The last use of a local, to recognise it as the target of `=`.
    last_use: Option<(ExprId, usize)>,
    /// The targets of the assignments being read, innermost last, and the
    /// last complete one.
    targets: Vec<Option<usize>>,
    last_target: Option<(ExprId, usize)>,
    /// An operand without parentheses ends where its last operator ended.
    /// These are the offset of the token after it, the operator and where
    /// that is.
    last_operator: Option<(u32, TokenKind, u32)>,
    pub last_assignment: Option<u32>,
    last_fold: Option<u32>,
    /// What folding left of an expression that had side effects, and whether
    /// that was one arm of a conditional.
    dropped: Option<(ExprId, bool)>,
    left_operators: Vec<Option<(TokenKind, u32)>>,
    /// The last statement was an `if` with an `else`, not inside braces.
    pub nested_else: bool,
    /// How many functions have a noreturn attribute since `checked`, the
    /// offset up to which all such attributes were compared with them, and
    /// whether any was left for a pointer, a member or a type.
    noreturn_functions: usize,
    checked: u32,
    noreturn_pointer: bool,
}

struct Use {
    pos: u32,
    used: bool,
    reads: u32,
    unused: bool,
    /// Parameters count only once their function has a body.
    parameter: bool,
    body: bool,
}

struct Static<'a> {
    name: &'a str,
    pos: u32,
    function: bool,
    inline: bool,
    constant: bool,
}

#[derive(Default)]
struct Attributes {
    unused: bool,
    noreturn: bool,
    pub format: Option<Format>,
}

impl<'a> Lints<'a> {
    #[cold]
    pub fn declare(&mut self, pos: u32, parameter: bool) {
        self.locals.push(Use {
            pos,
            used: false,
            reads: 0,
            unused: std::mem::take(&mut self.unused),
            parameter,
            body: false,
        });
    }

    #[cold]
    pub fn start(&mut self, pos: u32) {
        self.start = Some(pos);
        self.parameters = None;
    }

    #[cold]
    pub fn operator(&mut self, end: u32, op: Token) {
        self.last_operator = Some((end, op.kind, op.start));
    }

    #[cold]
    pub fn left_operand(&mut self, end: u32) {
        let last = self.last_operator.filter(|&(at, ..)| at == end);
        self.left_operators
            .push(last.map(|(_, kind, pos)| (kind, pos)));
    }

    /// Code that folding removed can have side effects.
    #[cold]
    pub fn fold(&mut self, end: u32) {
        self.last_fold = Some(end);
    }

    #[cold]
    pub fn function_body(&mut self) {
        // Each function has its own expressions.
        self.last_use = None;
        self.last_target = None;
        self.dropped = None;
        for local in &mut self.locals {
            local.body = true;
        }
    }

    pub fn format(&self, name: &str) -> Option<Format> {
        self.attributes.get(name)?.format
    }

    fn noreturn(&self, name: &str) -> bool {
        // These lose their attribute along with the rest of the header.
        matches!(
            name,
            "abort"
                | "exit"
                | "_exit"
                | "_Exit"
                | "quick_exit"
                | "longjmp"
                | "_longjmp"
                | "siglongjmp"
                | "pthread_exit"
                | "__assert_fail"
                | "__assert_perror_fail"
                | "err"
                | "errx"
                | "verr"
                | "verrx"
                | "__builtin_unreachable"
                | "__builtin_trap"
                | "__builtin_abort"
        ) || self.attributes.get(name).is_some_and(|a| a.noreturn)
    }
}

fn comparison(kind: TokenKind) -> bool {
    use TokenKind::*;
    matches!(kind, EqEq | Ne | Lt | Le | Gt | Ge)
}

impl<'a> Parser<'a, '_> {
    pub(super) fn warn(&mut self, flag: Flag, pos: u32, msg: &str) {
        self.lexer.warn(flag, pos, None, msg);
    }

    /// A pointer conversion that gcc accepts as well.
    #[cold]
    pub(super) fn lint_signedness(&mut self, from: Ty, to: Ty, pos: u32) {
        if self.lints.is_some() {
            let (from, to) = (self.describe(from), self.describe(to));
            let msg = format!(
                "pointer targets in conversion from '{from}' to '{to}' differ in signedness"
            );
            self.warn(Flag::PointerSign, pos, &msg);
        }
    }

    fn lints(&mut self) -> &mut Lints<'a> {
        self.lints.as_mut().expect("warnings are enabled")
    }

    // Declarations

    /// Collects the attributes of a declarator, which ends at the current
    /// token.
    fn declarator_hints(&mut self, pos: u32) -> Vec<Hint> {
        let start = self.lints().start.take();
        let mut hints = self.lexer.hints(start.unwrap_or(pos), self.tok.start);
        if let Some((first, last)) = self.lints().parameters.take() {
            hints.retain(|&(at, _)| at < first || at > last);
        }
        let hints: Vec<Hint> = hints.into_iter().map(|(_, hint)| hint).collect();
        if let Some(start) = start {
            let before = self.lexer.hints(start, pos);
            let unused = before.iter().any(|h| h.1 == Hint::Unused);
            self.lints().all_unused = unused;
        }
        let unused = hints.contains(&Hint::Unused);
        let lints = self.lints();
        lints.unused = lints.all_unused || unused;
        hints
    }

    #[cold]
    pub(super) fn lint_local(&mut self, token: Token) {
        let hints = self.declarator_hints(token.start);
        if hints.contains(&Hint::Noreturn) {
            // This can declare a function.
            let name = self.text(token);
            self.lints().attributes.entry(name).or_default().noreturn = true;
        }
    }

    #[cold]
    pub(super) fn lint_parameter(&mut self, start: u32) {
        let hints = self.lexer.hints(start, self.tok.start);
        self.lints().unused = hints.iter().any(|h| h.1 == Hint::Unused);
    }

    /// At the parenthesis that closes a parameter list.
    #[cold]
    pub(super) fn lint_parameters(&mut self, start: u32) {
        let end = self.tok.start;
        let lints = self.lints();
        let start = lints
            .parameters
            .map_or(start, |(first, _)| first.min(start));
        lints.parameters = Some((start, end));
    }

    #[cold]
    pub(super) fn lint_file_scope(&mut self, token: Token, ty: Ty, spec: &specifiers::Storage) {
        let name = self.text(token);
        let hints = self.declarator_hints(token.start);
        let function = matches!(self.types[ty].kind, Kind::Function(_));
        let constant = self.types.target_quals(ty).contains(Quals::CONST);
        let internal = spec.class == Some(TokenKind::KwStatic);
        let format = hints.iter().find_map(|hint| match hint {
            Hint::Format(format) => Some(*format),
            _ => None,
        });
        let format = format.or_else(|| {
            let known = format::library(name, true).filter(|_| function);
            known.filter(|_| self.lexer.in_system_header(token.start))
        });
        let lints = self.lints();
        if function {
            let noreturn = hints.iter().filter(|hint| **hint == Hint::Noreturn);
            lints.noreturn_functions += noreturn.count();
        }
        let unused = std::mem::take(&mut lints.unused);
        if unused || spec.noreturn || format.is_some() || !hints.is_empty() {
            let attributes = lints.attributes.entry(name).or_default();
            attributes.unused |= unused;
            attributes.noreturn |= spec.noreturn || hints.contains(&Hint::Noreturn);
            attributes.format = format.or(attributes.format);
        }
        // Point at the definition if there is one.
        if let Some(&old) = lints.static_names.get(name) {
            let old = &mut lints.statics[old];
            old.pos = token.start;
            old.inline |= spec.inline;
        } else if internal {
            lints.static_names.insert(name, lints.statics.len());
            lints.statics.push(Static {
                name,
                pos: token.start,
                function,
                inline: spec.inline,
                constant,
            });
        }
        if internal && function && name == "main" {
            self.warn(
                Flag::Main,
                token.start,
                "'main' is normally a non-static function",
            );
        }
    }

    /// At the end of the translation unit.
    #[cold]
    pub(super) fn lint_file(&mut self) {
        let Some(lints) = &mut self.lints else {
            return;
        };
        for item in std::mem::take(&mut lints.statics) {
            let name = item.name;
            let defined = match self.func_ids.get(name) {
                Some(id) => self.funcs[id.0 as usize].defined,
                None => true,
            };
            let lints = self.lints();
            if item.inline
                || lints.names.contains(name)
                || lints.attributes.get(name).is_some_and(|a| a.unused)
            {
                continue;
            }
            let flag = match (item.function, item.constant) {
                (true, _) => Flag::UnusedFunction,
                (_, false) => Flag::UnusedVariable,
                // A header can define a constant that not every file needs.
                _ if !self.lexer.in_main_file(item.pos) => continue,
                _ => Flag::UnusedConstVariable,
            };
            let what = if defined {
                "defined but not used"
            } else {
                "declared 'static' but never defined"
            };
            self.warn(flag, item.pos, &format!("'{name}' {what}"));
        }
    }

    // Uses of names

    #[cold]
    pub(super) fn lint_use(&mut self, name: &'a str, id: Option<ExprId>) {
        let local = self.locals.iter().rposition(|l| l.name == name);
        // A recursive call alone does not make a function used.
        let own = self.function_name.is_some_and(|(own, _)| own == name);
        let external = local.is_none_or(|i| self.locals[i].data.is_some());
        let lints = self.lints();
        if external && !own {
            lints.names.insert(name);
        }
        if let Some(index) = local {
            let local = &mut lints.locals[index];
            local.used = true;
            local.reads += 1;
            lints.last_use = id.map(|id| (id, index));
        }
    }

    /// The expression just read is the left side of a plain assignment.
    #[cold]
    pub(super) fn lint_target(&mut self, id: ExprId) {
        let lints = self.lints();
        let target = lints.last_use.filter(|&(last, _)| last == id);
        lints.targets.push(target.map(|(_, index)| index));
    }

    /// The value of an expression is not used, so an assignment does not
    /// read its target.
    #[cold]
    pub(super) fn lint_unused(&mut self, ast: &Ast, value: ParsedExpr) {
        // A cast to void says that this is intended.
        if value.ty == Ty::VOID {
            return;
        }
        let id = match ast.expr(value.id) {
            Expr::Comma(_, right) => right,
            _ => value.id,
        };
        let lints = self.lints();
        if let Some((_, index)) = lints.last_target.take_if(|&mut (last, _)| last == id) {
            lints.locals[index].reads -= 1;
        }
    }

    /// Before the locals from `first` go out of scope.
    #[cold]
    pub(super) fn lint_scope(&mut self, first: usize) {
        let ended = self.lints().locals.split_off(first);
        for (i, local) in ended.into_iter().enumerate() {
            let Local { name, data, .. } = self.locals[first + i];
            if local.reads > 0
                || local.unused
                || local.parameter && !local.body
                || matches!(data, Some(DataRef::Function(_)))
            {
                continue;
            }
            let (flag, msg) = match (local.parameter, local.used) {
                (true, false) => (Flag::UnusedParameter, format!("unused parameter '{name}'")),
                (true, true) => (
                    Flag::UnusedButSetParameter,
                    format!("parameter '{name}' set but not used"),
                ),
                (false, false) => (Flag::UnusedVariable, format!("unused variable '{name}'")),
                (false, true) => (
                    Flag::UnusedButSetVariable,
                    format!("variable '{name}' set but not used"),
                ),
            };
            self.warn(flag, local.pos, &msg);
        }
    }

    #[cold]
    pub(super) fn lint_labels(&mut self) {
        let mut unused: Vec<_> = self
            .labels
            .iter()
            .filter(|(_, label)| !label.used)
            .map(|(&name, label)| (label.pos, name))
            .collect();
        unused.sort_unstable();
        for (pos, name) in unused {
            let msg = format!("label '{name}' defined but not used");
            self.warn(Flag::UnusedLabel, pos, &msg);
        }
    }

    /// Whether an attribute after the label says that it can be unused.
    pub(super) fn label_hint(&self) -> bool {
        let at = self.tok.start;
        self.lints.is_some() && self.lexer.hints(at, at).iter().any(|h| h.1 == Hint::Unused)
    }

    // Expressions and statements

    #[cold]
    pub(super) fn lint_assignment(&mut self, id: ExprId) {
        let end = self.tok.start;
        let lints = self.lints();
        lints.last_assignment = Some(end);
        let target = lints.targets.pop().expect("an assignment is open");
        lints.last_target = target.map(|index| (id, index));
    }

    /// At the end of a controlling expression.
    #[cold]
    pub(super) fn lint_condition(&mut self, start: u32) {
        let end = self.tok.start;
        if self.lints().last_assignment == Some(end) {
            let msg = "suggest parentheses around assignment used as truth value";
            self.warn(Flag::Parentheses, start, msg);
        }
    }

    /// After both operands of a binary operator.
    #[cold]
    pub(super) fn lint_operator(&mut self, ast: &Ast, op: Token, right: ParsedExpr) {
        use TokenKind::*;
        let end = self.tok.start;
        let lints = self.lints();
        lints.left_operand(end);
        let b = lints.left_operators.pop().unwrap();
        let a = lints.left_operators.pop().unwrap();
        lints.operator(end, op);
        if a.is_none() && b.is_none() {
            return;
        }
        // The offending operand, on either side.
        let find = |test: &dyn Fn(TokenKind) -> bool| {
            [a, b].into_iter().flatten().find(|&(kind, _)| test(kind))
        };
        let either = |wanted| find(&|kind| kind == wanted);
        let compared = find(&comparison);
        let sum = either(Plus).or_else(|| either(Minus));
        let text = self.text(op);
        let sign = match sum {
            Some((Plus, _)) => '+',
            _ => '-',
        };
        let arithmetic = sum.or_else(|| either(Amp)).or_else(|| {
            let xor = either(Caret);
            xor.filter(|_| op.kind == Pipe)
        });
        let (found, msg) = match op.kind {
            Shl | Shr => (
                sum,
                format!("suggest parentheses around '{sign}' inside '{text}'"),
            ),
            PipePipe => (
                either(AmpAmp),
                "suggest parentheses around '&&' within '||'".into(),
            ),
            Pipe | Caret if arithmetic.is_some() => (
                arithmetic,
                format!("suggest parentheses around arithmetic in operand of '{text}'"),
            ),
            Amp if sum.is_some() => (
                sum,
                format!("suggest parentheses around '{sign}' in operand of '&'"),
            ),
            Pipe | Caret | Amp | EqEq | Ne if compared.is_some() => (
                compared,
                format!("suggest parentheses around comparison in operand of '{text}'"),
            ),
            Pipe | Amp => (
                a.filter(|a| a.0 == Bang && !truth_value(ast, right)),
                format!(
                    "suggest parentheses around operand of '!' or change '{text}' to \
                     '{text}{text}' or '!' to '~'"
                ),
            ),
            Lt | Le | Gt | Ge => (
                a.filter(|a| matches!(a.0, Lt | Le | Gt | Ge)),
                "comparisons like 'X<=Y<=Z' do not have their mathematical meaning".into(),
            ),
            _ => return,
        };
        if let Some((_, pos)) = found {
            self.warn(Flag::Parentheses, pos, &msg);
        }
    }

    #[cold]
    pub(super) fn lint_subscript(&mut self, pos: u32, index: ParsedExpr) {
        if index.ty == Ty::CHAR {
            self.warn(Flag::CharSubscripts, pos, "array subscript has type 'char'");
        }
    }

    #[cold]
    pub(super) fn lint_comma(&mut self, ast: &Ast, left: ParsedExpr, pos: u32) {
        self.lint_unused(ast, left);
        if left.ty != Ty::VOID && self.pointless(ast, left.id) && !left.form.place() {
            // gcc looks at the whole operand, before folding.
            let (id, nested) = match ast.expr(left.id) {
                Expr::Comma(_, right) => (right, true),
                _ => (left.id, false),
            };
            let msg = match self.lints().dropped.filter(|last| last.0 == id) {
                Some((_, arm)) if arm || nested => return,
                Some(_) => "value computed is not used",
                None => "left-hand operand of comma expression has no effect",
            };
            self.warn(Flag::UnusedValue, pos, msg);
        }
    }

    /// Folding dropped the operands and left `result`.
    #[cold]
    pub(super) fn lint_dropped(
        &mut self,
        ast: &Ast,
        operands: [ExprId; 2],
        result: ExprId,
        arm: bool,
    ) {
        let lints = self.lints();
        // An operand can be what is left of such an expression itself.
        let last = lints.dropped.filter(|(id, _)| operands.contains(id));
        if last.is_some() || operands.iter().any(|&id| !effect_free(ast, id)) {
            lints.dropped = Some((result, arm || last.is_some_and(|last| last.1)));
        }
    }

    /// An expression statement that started at `first`. Never report a plain
    /// access, which can be there to make a volatile object's value visible.
    #[cold]
    pub(super) fn lint_statement(&mut self, ast: &Ast, value: ParsedExpr, first: Token) {
        self.lint_unused(ast, value);
        let end = self.tok.start;
        if value.ty == Ty::VOID || value.form.place() || self.lints().last_fold == Some(end) {
            return;
        }
        let constant = constants::integer(ast, value.id).is_some();
        let msg = if let Expr::Comma(_, right) = ast.expr(value.id) {
            if !self.pointless(ast, right) {
                return;
            }
            "right-hand operand of comma expression has no effect"
        } else if self.pointless(ast, value.id) {
            // Folding hides the calls that a larger constant contained.
            if constant && first.start + first.len != end {
                return;
            }
            "statement with no effect"
        } else if self.unused_value(ast, value.id) {
            "value computed is not used"
        } else {
            return;
        };
        self.warn(Flag::UnusedValue, first.start, msg);
    }

    fn unused_value(&self, ast: &Ast, id: ExprId) -> bool {
        match ast.expr(id) {
            Expr::Cast(inner, ..) => self.unused_value(ast, inner),
            Expr::LogicalAnd(_, right) | Expr::LogicalOr(_, right) => !ends_in_constant(ast, right),
            Expr::Unary(UnaryOp::Plus, inner, _) => self.unused_value(ast, inner),
            Expr::Unary(..) | Expr::Binary(..) => true,
            _ => false,
        }
    }

    // Accesses count as effects here if nothing is computed from them.
    fn pointless(&self, ast: &Ast, id: ExprId) -> bool {
        match ast.expr(id) {
            Expr::Local(..) | Expr::Global(..) | Expr::Deref(..) => false,
            Expr::Int(_) | Expr::Number(..) | Expr::Extended(_) | Expr::Function(_) => true,
            Expr::Cast(inner, ..) => self.pointless(ast, inner),
            _ => effect_free(ast, id),
        }
    }

    #[cold]
    pub(super) fn lint_empty_body(&mut self, pos: u32, what: &str) {
        let msg = format!("suggest braces around empty body in {what} statement");
        self.warn(Flag::EmptyBody, pos, &msg);
    }

    /// After the first substatement of an `if`, which began at `body`.
    #[cold]
    pub(super) fn lint_if(&mut self, tok: Token, body: Token) {
        // An `else` that follows belongs to this `if`.
        if self.tok.kind == TokenKind::KwElse {
            return;
        }
        if body.kind == TokenKind::Semi {
            self.lint_empty_body(body.start, "an 'if'");
        }
        if std::mem::take(&mut self.lints().nested_else) {
            let msg = "suggest explicit braces to avoid ambiguous 'else'";
            self.warn(Flag::DanglingElse, tok.start, msg);
        }
    }

    /// At the closing brace of a function with a result.
    #[cold]
    pub(super) fn lint_return(&mut self, ast: &Ast, name: &str, body: StmtList) {
        // Reaching the end of main returns 0 (C11 5.1.2.2.3).
        if self.return_ty == Ty::VOID || name == "main" {
            return;
        }
        let end = self.tok.start;
        let checked = self.lints().checked;
        let hints = self.lexer.hints(checked, end);
        let lints = self.lints();
        let noreturn = hints.iter().filter(|h| h.1 == Hint::Noreturn).count();
        lints.noreturn_pointer |= noreturn > std::mem::take(&mut lints.noreturn_functions);
        lints.checked = end + 1;
        let lints = self.lints.as_ref().expect("warnings are enabled");
        // The type of a pointer does not tell whether it has the attribute,
        // so suspect all of them once there is one.
        let noreturn = |id: Option<FuncId>| match id {
            Some(id) => lints.noreturn(self.funcs[id.0 as usize].name),
            None => lints.noreturn_pointer,
        };
        if flow::reaches_end(ast, body, &noreturn) {
            self.warn(
                Flag::ReturnType,
                self.tok.start,
                "control reaches end of non-void function",
            );
        }
    }

    /// The name of a type in the words of gcc, for messages.
    pub(super) fn describe(&self, ty: Ty) -> String {
        self.describe_within(ty, false)
    }

    fn describe_within(&self, ty: Ty, parameter: bool) -> String {
        let name = match ty {
            Ty::BOOL => "_Bool",
            Ty::CHAR => "char",
            Ty::SCHAR => "signed char",
            Ty::UCHAR => "unsigned char",
            Ty::SHORT => "short int",
            Ty::USHORT => "short unsigned int",
            Ty::INT => "int",
            Ty::UINT => "unsigned int",
            Ty::LONG => "long int",
            Ty::ULONG => "long unsigned int",
            Ty::LLONG => "long long int",
            Ty::ULLONG => "long long unsigned int",
            Ty::FLOAT => "float",
            Ty::DOUBLE => "double",
            Ty::LONG_DOUBLE => "long double",
            Ty::VOID => "void",
            Ty::VA_LIST => "va_list",
            _ => return self.describe_derived(ty, parameter),
        };
        name.to_owned()
    }

    fn describe_derived(&self, ty: Ty, parameter: bool) -> String {
        // The declarator around a name that is not there.
        let mut declarator = String::new();
        let mut ty = ty;
        let mut quals;
        loop {
            let group = |text: String| {
                if text.starts_with('*') {
                    format!("({text})")
                } else {
                    text
                }
            };
            quals = self.qualifiers(ty);
            ty = self.types.plain(ty);
            match self.types[ty].kind {
                Kind::Pointer(target) => {
                    declarator = match (quals.as_str(), declarator.as_str()) {
                        ("", inner) => format!("*{inner}"),
                        (quals, inner) if inner.is_empty() || inner.starts_with('*') => {
                            format!("* {quals}{inner}")
                        }
                        (quals, inner) => format!("* {quals} {inner}"),
                    };
                    ty = target;
                }
                Kind::Array(element, count) => {
                    let count = count.map_or(String::new(), |n| n.to_string());
                    declarator = format!("{}[{count}]", group(declarator));
                    ty = element;
                }
                Kind::Vla(element, _) => {
                    declarator = format!("{}[*]", group(declarator));
                    ty = element;
                }
                // Nested parameter lists can double with each typedef.
                Kind::Function(_) if parameter => {
                    declarator = format!("{}(...)", group(declarator));
                    ty = self.types.signature(ty).result;
                }
                Kind::Function(_) => {
                    let sig = self.types.signature(ty);
                    let describe = |&p: &Ty| self.describe_within(p, true);
                    let mut params: Vec<_> = sig.params.iter().map(describe).collect();
                    if sig.variadic {
                        params.push("...".into());
                    } else if params.is_empty() {
                        params.push("void".into());
                    }
                    declarator = format!("{}({})", group(declarator), params.join(", "));
                    ty = sig.result;
                }
                _ => break,
            }
        }
        let base = if matches!(self.types[ty].kind, Kind::Struct(_)) && ty != Ty::VA_LIST {
            let kind = if self.types.is_union(ty) {
                "union"
            } else {
                "struct"
            };
            let tag = self.tags.iter().rev().find(|t| t.1 == ty);
            format!("{kind} {}", tag.map_or("<anonymous>", |t| t.0))
        } else {
            self.describe(ty)
        };
        let words = [quals, base, declarator];
        let words = words.into_iter().filter(|word| !word.is_empty());
        words.collect::<Vec<_>>().join(" ")
    }

    fn qualifiers(&self, ty: Ty) -> String {
        let quals = ty.quals();
        let words = [
            (matches!(self.types[ty].kind, Kind::Atomic(..)), "_Atomic"),
            (quals.contains(Quals::CONST), "const"),
            (quals.contains(Quals::VOLATILE), "volatile"),
            (quals.contains(Quals::RESTRICT), "restrict"),
        ];
        let words = words.into_iter().filter(|word| word.0).map(|word| word.1);
        words.collect::<Vec<_>>().join(" ")
    }
}

/// Whether an operand leaves no value but that of a constant. gcc does not
/// complain about `n > 9 && (big = 1);`, as opposed to `(big = n)`, nor
/// about a conditional operand. Incrementing a _Bool stores a constant 1,
/// and after `flags |= 4` the value is known not to be zero.
fn ends_in_constant(ast: &Ast, id: ExprId) -> bool {
    let boolean = |id| match ast.expr(id) {
        Expr::Local(_, width) | Expr::Global(_, width) | Expr::Deref(_, width) => {
            width.scalar() == Width::Bool
        }
        _ => false,
    };
    let constant = |id| {
        let expr = ast.expr(id);
        matches!(expr, Expr::Address(_) | Expr::Local(_, Width::Block(_)))
            || constants::truth(ast, id).is_some()
            || ends_in_constant(ast, id)
    };
    match ast.expr(id) {
        Expr::Assign(_, value, _) | Expr::AssignOp(BinaryOp::BitOr, _, value, _) => constant(value),
        Expr::Comma(_, right) => constant(right),
        Expr::Binary(BinaryOp::BitOr, left, right, _) => constant(left) || constant(right),
        Expr::Conditional(..) => true,
        Expr::Increment {
            target,
            delta: 1,
            postfix: false,
            ..
        } => boolean(target),
        Expr::Cast(inner, ..)
        | Expr::Unary(_, inner, _)
        | Expr::LogicalAnd(_, inner)
        | Expr::LogicalOr(_, inner) => ends_in_constant(ast, inner),
        _ => false,
    }
}

fn truth_value(ast: &Ast, value: ParsedExpr) -> bool {
    use BinaryOp::*;
    value.ty == Ty::BOOL
        || matches!(constants::integer(ast, value.id), Some(0 | 1))
        || match ast.expr(value.id) {
            Expr::LogicalAnd(..)
            | Expr::LogicalOr(..)
            | Expr::Unary(UnaryOp::LogicalNot, ..)
            | Expr::Binary(
                Eq | Ne | Lt | Le | Gt | Ge | PtrEq | PtrNe | PtrLt | PtrLe | PtrGt | PtrGe,
                ..,
            ) => true,
            Expr::Cast(inner, ..) => matches!(
                ast.expr(inner),
                Expr::LogicalAnd(..)
                    | Expr::LogicalOr(..)
                    | Expr::Unary(UnaryOp::LogicalNot, ..)
                    | Expr::Binary(Eq | Ne | Lt | Le | Gt | Ge, ..)
            ),
            _ => false,
        }
}

fn effect_free(ast: &Ast, id: ExprId) -> bool {
    let free = |id| effect_free(ast, id);
    match ast.expr(id) {
        Expr::Int(_)
        | Expr::Number(..)
        | Expr::Extended(_)
        | Expr::Function(_)
        | Expr::Local(..)
        | Expr::Global(..) => true,
        Expr::Deref(a, _) | Expr::Address(a) | Expr::Cast(a, ..) | Expr::Unary(_, a, _) => free(a),
        Expr::Binary(_, a, b, _)
        | Expr::LogicalAnd(a, b)
        | Expr::LogicalOr(a, b)
        | Expr::Comma(a, b) => free(a) && free(b),
        Expr::Conditional(a, b, c) => free(a) && free(b) && free(c),
        _ => false,
    }
}
