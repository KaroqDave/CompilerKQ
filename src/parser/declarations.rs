//! Type specifiers, declarators and the layout of local and static objects.

use super::specifiers::{Origin, Storage};
use super::*;
use crate::codegen::{Cache, Cached};

pub enum Definition<'a, 'cache> {
    Parsed(Function<'a>),
    Cached(FuncId, Cached<'cache>),
}

fn qualifier(kind: TokenKind) -> Option<Quals> {
    match kind {
        TokenKind::KwConst => Some(Quals::CONST),
        TokenKind::KwVolatile => Some(Quals::VOLATILE),
        TokenKind::KwRestrict => Some(Quals::RESTRICT),
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct Effects {
    pub(super) called: Vec<FuncId>,
    pub(super) declares: bool,
}

/// A pointer in a declarator, with where to report its qualifiers and
/// where it has `_Atomic`.
struct Star {
    quals: Quals,
    pos: u32,
    atomic: Option<u32>,
}

// Read from the name outwards, then apply in reverse: *a[3] is an array
// of pointers, whereas (*a)[3] is a pointer to an array.
enum Derived {
    Pointer(Star),
    Array(Option<u32>, u32),
    Runtime(ExprId, u32),
    Unspecified(u32),
    Function(usize, bool, u32),
}

// Nested declarators push their parts and parameter types above the
// enclosing declarator. Each function part records where its list starts.
#[derive(Default)]
pub(super) struct Declarators {
    parts: Vec<Derived>,
    params: Vec<Ty>,
    // The stars read so far.
    stars: Vec<Star>,
}

// Only the first declarator at file scope can introduce a function body.
// Its parameters stay in scope until we know if a body follows.
enum Declarator {
    External(Option<Parameters>),
    Named,
    Local,
    Member,
    // Where it has a [*] bound, and the qualifiers inside its brackets.
    Parameter(Option<u32>, Quals),
    TypeName,
    RuntimeType,
}

/// A page, to which both linkers align segments.
const STATIC_ALIGNMENT: u32 = 4096;

#[derive(Default)]
struct Parameters {
    bindings: Vec<(Ty, u32, Option<usize>)>,
    bounds: Vec<StmtId>,
    star: Option<u32>,
    last: Option<Token>,
}

// A probe borrows only one declaration's tokens. Names and layouts from
// accepted declarations survive the next refill of the preprocessor.
#[derive(Default)]
pub struct HeaderTypes<'a> {
    ast: Ast,
    types: Option<Types<'a>>,
    incomplete: Vec<Ty>,
    tags: Vec<(&'a str, Ty)>,
    names: specifiers::Names<'a>,
    forward_enums: Vec<usize>,
    declarators: Declarators,
}

impl<'a> HeaderTypes<'a> {
    pub fn accepts(&mut self, src: &'a [u8], base: u32, input: &[Token]) -> bool {
        let mut lexer = Lexer::declaration(src, base, input);
        let Ok(tok) = lexer.next_token() else {
            return false;
        };
        let before = (self.tags.len(), self.names.len());
        let types = self.types.take().unwrap_or_else(Types::new);
        let checkpoint = types.checkpoint();
        // Only a definition can change an existing layout by completing
        // a forward-declared record.
        self.incomplete.clear();
        if input.iter().any(|t| t.kind == TokenKind::LBrace) {
            self.incomplete
                .extend(self.tags.iter().filter_map(|&(_, ty)| {
                    let layout = types[ty];
                    (layout.size == 0 && matches!(layout.kind, Kind::Struct(_))).then_some(ty)
                }));
        }
        let mut parser = Parser::with_types(lexer, tok, types);
        parser.tags = std::mem::take(&mut self.tags);
        parser.names = std::mem::take(&mut self.names);
        parser.forward_enums = std::mem::take(&mut self.forward_enums);
        parser.declarators = std::mem::take(&mut self.declarators);
        let accepted = matches!(parser.next_function(&mut self.ast, None), Ok(None));
        if !accepted {
            parser.declarators.parts.clear();
            parser.declarators.params.clear();
            parser.declarators.stars.clear();
            parser.truncate_tags(before.0);
            parser.names.truncate(before.1);
            parser.types.rollback(checkpoint, &self.incomplete);
        }
        self.declarators = parser.declarators;
        self.types = Some(parser.types);
        self.tags = parser.tags;
        self.names = parser.names;
        self.forward_enums = parser.forward_enums;
        accepted
    }
}

impl<'a> Parser<'a, '_> {
    pub fn next_function<'cache>(
        &mut self,
        ast: &mut Ast,
        mut cache: Option<&mut Cache<'cache>>,
    ) -> Result<Option<Definition<'a, 'cache>>, Error> {
        loop {
            ast.clear();
            if self.tok.kind == TokenKind::Eof {
                // A later file-scope declaration can turn an inline body
                // into the external definition (C11 6.7.4).
                while let Some((func, body)) = self.inline_bodies.pop() {
                    let info = &mut self.funcs[func.id.0 as usize];
                    if !info.inline_only {
                        *ast = body;
                        return Ok(Some(Definition::Parsed(func)));
                    }
                    info.defined = false;
                }
                return Ok(None);
            }
            if let Some(cache) = cache.as_deref_mut() {
                cache.declaration(&mut self.lexer, self.tok);
            }
            // A replay still goes through the current scope. A pre-existing
            // binding needs the usual redeclaration checks and diagnostics.
            if self.tok.kind == TokenKind::KwTypedef {
                if let Some((token, ty)) = self.lexer.replay_alias(self.tok) {
                    let name = self.text(token);
                    if self.visible_name(name).is_none()
                        && !self.globals.contains_key(name)
                        && !self.func_ids.contains_key(name)
                    {
                        if let Some(trace) = cache.as_deref().and_then(|c| c.trace.as_ref()) {
                            trace.borrow_mut().name(name);
                        }
                        // Only aliases of basic types are replayed.
                        self.origin = Origin::Plain;
                        self.add_typedef(token, ty)?;
                        for _ in 0..4 {
                            self.bump()?;
                        }
                        crate::stats::Metric::Aliases.add(1);
                        continue;
                    }
                }
            }
            // An empty declaration often remains after macro expansion.
            if self.eat(TokenKind::Semi)? {
                continue;
            }
            if self.tok.kind == TokenKind::KwStaticAssert {
                self.static_assert(ast)?;
                continue;
            }

            let mut leading = 1;
            if !self.starts_type() {
                leading = self.object_alignment(ast, STATIC_ALIGNMENT)?;
                if leading == 1 || !self.starts_type() {
                    return Err(self.unexpected("a function"));
                }
            }
            if let Some(lints) = &mut self.lints {
                lints.start(self.tok.start);
            }
            let mut spec = Storage::default();
            let base = self.specifiers(ast, Some(&mut spec))?;
            let storage = spec.class;
            let undefined = self.undefined_enum;
            let origin = self.origin;
            if storage.is_none()
                && spec.function_specifier().is_none()
                && !spec.thread
                && self.tag_only(base)?
            {
                continue;
            }
            self.frame_max = 0;
            let typedef = storage == Some(TokenKind::KwTypedef);
            let mut first = true;
            loop {
                // An initializer can have named other types.
                self.origin = origin;
                let mut context = if first && !typedef {
                    Declarator::External(None)
                } else {
                    Declarator::Named
                };
                let (token, ty) = self.derived(ast, base, &mut context)?;
                let token = token.ok_or_else(|| self.unexpected("a variable name"))?;
                if let Some(trace) = cache.as_deref().and_then(|c| c.trace.as_ref()) {
                    trace.borrow_mut().name(self.text(token));
                }
                let is_function = matches!(self.types[ty].kind, Kind::Function(_));
                if leading > 1 && (is_function || typedef) {
                    return Err(Error::at(
                        token.start,
                        "this alignment attribute requires an object",
                    ));
                }
                spec.check_function(is_function, token.start)?;
                if !typedef {
                    self.file_name(token, storage == Some(TokenKind::KwStatic))?;
                    if self.lints.is_some() {
                        self.lint_file_scope(token, ty, &spec);
                    }
                    if self.origin != Origin::Plain {
                        self.enum_globals.insert(self.text(token), self.origin);
                    }
                }
                if typedef {
                    self.add_typedef(token, ty)?;
                    self.lexer.record_alias(ty);
                } else if is_function {
                    let id = self.declare_function(token, ty)?;
                    if self.tok.kind == TokenKind::Redirect && storage == Some(TokenKind::KwExtern)
                    {
                        self.redirects.push((id, self.text(self.tok)));
                        self.bump()?;
                    }
                    let inline_only = spec.inline
                        && storage != Some(TokenKind::KwExtern)
                        && !self.internal.contains(self.text(token));
                    let info = &mut self.funcs[id.0 as usize];
                    info.inline_only &= inline_only;
                    info.inline |= spec.inline;
                    if first && self.tok.kind == TokenKind::LBrace {
                        let Declarator::External(Some(params)) = context else {
                            return Err(Error::at(
                                token.start,
                                "a function definition requires a parameter list",
                            ));
                        };
                        // Deferred inline bodies can still be discarded at EOF.
                        let defer = self.funcs[id.0 as usize].inline_only;
                        if let Some(trace) = cache.as_deref().and_then(|c| c.trace.as_ref()) {
                            trace
                                .borrow_mut()
                                .function(self.text(token), self.tok.start);
                        }
                        let active = cache.as_deref_mut().filter(|_| !defer);
                        match self.function(ast, token, id, params, active)? {
                            Definition::Parsed(func) if defer => {
                                self.inline_bodies.push((func, std::mem::take(ast)));
                                break;
                            }
                            definition => return Ok(Some(definition)),
                        }
                    }
                    if first && !matches!(self.tok.kind, TokenKind::Semi | TokenKind::Comma) {
                        return Err(self.unexpected("'{' or ';'"));
                    }
                } else {
                    if storage != Some(TokenKind::KwExtern) {
                        self.check_enum(undefined, ty)?;
                    }
                    let align = self.object_alignment(ast, STATIC_ALIGNMENT)?.max(leading);
                    let name = self.text(token);
                    let align = self.global_alignment(token, align)?;
                    self.check_thread(token, spec.thread)?;
                    if spec.thread {
                        let tentative = storage != Some(TokenKind::KwExtern);
                        self.declare_object(token, ty, tentative, true)?;
                        if self.tok.kind == TokenKind::Assign {
                            self.thread_global(ast, token, align)?;
                        }
                    } else if self.tok.kind == TokenKind::Assign {
                        let ty = self.object_type(token, ty)?;
                        if let Some((_, DataRef::Bytes(_))) = self.globals.get(name) {
                            return Err(Error::at(
                                token.start,
                                format!("redefinition of '{name}'"),
                            )
                            .previous(name));
                        }
                        self.object(ast, Some(token), ty, token.start, true, align)?;
                    } else {
                        let tentative = storage != Some(TokenKind::KwExtern);
                        self.declare_object(token, ty, tentative, false)?;
                    }
                }
                if !self.eat(TokenKind::Comma)? {
                    self.expect(TokenKind::Semi, "';'")?;
                    break;
                }
                first = false;
            }
        }
    }

    fn global_alignment(&mut self, token: Token, align: u32) -> Result<u32, Error> {
        let name = self.text(token);
        let old = self.alignments.get(name).copied().unwrap_or(1);
        if align > old {
            let addr = match self.globals.get(name) {
                Some(&(_, DataRef::Bytes(addr))) => Some(addr),
                _ => self.thread_definition(name),
            };
            if let Some(addr) = addr {
                if addr % align != 0 {
                    return Err(Error::at(
                        token.start,
                        "alignment conflicts with earlier definition",
                    ));
                }
            }
            self.alignments.insert(name, align);
        }
        Ok(old.max(align))
    }

    fn object_alignment(&mut self, ast: &mut Ast, max: u32) -> Result<u32, Error> {
        use TokenKind::*;
        if self.tok.kind != Ident || self.text(self.tok) != "__attribute__" {
            return Ok(1);
        }
        // The declaration still needs the origin of its own type.
        let origin = self.origin;
        self.bump()?;
        self.expect(LParen, "'('")?;
        self.expect(LParen, "'('")?;
        if !matches!(self.text(self.tok), "aligned" | "__aligned__") {
            return Err(self.unexpected("an object alignment attribute"));
        }
        self.bump()?;
        let align = self.alignment_value(ast, max)?;
        self.expect(RParen, "')'")?;
        self.expect(RParen, "')'")?;
        self.origin = origin;
        Ok(align)
    }

    fn file_name(&mut self, token: Token, internal: bool) -> Result<(), Error> {
        let name = self.text(token);
        if self.visible_name(name).is_some() {
            return Err(Error::at(token.start, format!("redefinition of '{name}'")).previous(name));
        }
        self.block_only.remove(name);
        if internal
            && self.internal.insert(name)
            && (self.func_ids.contains_key(name) || self.globals.contains_key(name))
        {
            return Err(Error::at(
                token.start,
                format!("static declaration of '{name}' follows a non-static declaration"),
            )
            .previous(name));
        }
        Ok(())
    }

    fn object_type(&mut self, token: Token, ty: Ty) -> Result<Ty, Error> {
        let name = self.text(token);
        if self.func_ids.contains_key(name) {
            return Err(
                Error::at(token.start, format!("'{name}' is already a function")).previous(name),
            );
        }
        if ty.unqualified() == Ty::VOID {
            return Err(Error::at(token.start, "an object cannot have type 'void'"));
        }
        if let Some(&(old, _)) = self.globals.get(name) {
            return self.types.composite(old, ty).ok_or_else(|| {
                Error::at(token.start, format!("conflicting types for '{name}'")).previous(name)
            });
        }
        Ok(ty)
    }

    fn declare_object(
        &mut self,
        token: Token,
        ty: Ty,
        tentative: bool,
        thread: bool,
    ) -> Result<(), Error> {
        let name = self.text(token);
        let ty = self.object_type(token, ty)?;
        if let Some((old, data)) = self.globals.get_mut(name) {
            *old = ty;
            if let (true, DataRef::Symbol(i) | DataRef::Thread(i)) = (tentative, *data) {
                self.symbols[i as usize]
                    .tentative
                    .get_or_insert(token.start);
            }
        } else {
            let index = self.symbols.len() as u32;
            self.symbols.push(ObjectSymbol {
                name,
                tentative: tentative.then_some(token.start),
                thread: None,
                local: false,
            });
            let data = if thread {
                DataRef::Thread(index)
            } else {
                DataRef::Symbol(index)
            };
            self.globals.insert(name, (ty, data));
        }
        Ok(())
    }

    // Only objects still tentative at the end of the translation unit
    // need zero-filled storage. An incomplete array then has one element.
    pub(super) fn finish_tentatives(&mut self) -> Result<(), Error> {
        for i in 0..self.symbols.len() {
            let ObjectSymbol {
                name,
                tentative: Some(pos),
                ..
            } = self.symbols[i]
            else {
                continue;
            };
            if let DataRef::Thread(symbol) = self.globals[name].1 {
                self.finish_thread(symbol, pos)?;
                continue;
            }
            let (mut ty, DataRef::Symbol(_)) = self.globals[name] else {
                continue;
            };
            if let Kind::Array(element, None) = self.types[ty].kind {
                ty = self.types.array(element, Some(1), pos)?;
            }
            let align = self.alignments.get(name).copied().unwrap_or(1);
            let Expr::Global(data, _) = self.allocate_object(ty, pos, true, false, align)? else {
                unreachable!()
            };
            self.globals.insert(name, (ty, data));
        }
        Ok(())
    }

    pub(super) fn declare_function(&mut self, token: Token, ty: Ty) -> Result<FuncId, Error> {
        let name = self.text(token);
        let sig = self.types.signature(ty);
        if self.globals.contains_key(name) {
            return Err(
                Error::at(token.start, format!("conflicting types for '{name}'")).previous(name),
            );
        }
        if name == "main" {
            if sig.result != Ty::INT {
                return Err(Error::at(token.start, "'main' must return 'int'"));
            }
            let hosted = matches!(sig.params.as_slice(), [argc, argv]
                if *argc == Ty::INT && matches!(self.types[*argv].kind,
                    Kind::Pointer(p) if matches!(self.types[p].kind,
                        Kind::Pointer(c) if c.unqualified() == Ty::CHAR)));
            if sig.variadic || (!sig.params.is_empty() && !hosted) {
                return Err(Error::at(
                    token.start,
                    "'main' must take no parameters or (int, char **)",
                ));
            }
            self.hosted_main = hosted;
        }
        if let Some(&id) = self.func_ids.get(name) {
            let old = self.funcs[id.0 as usize].ty;
            if old != ty {
                let previous = self.types.signature(old);
                if previous.params.len() != sig.params.len() {
                    return Err(Error::at(
                        token.start,
                        format!(
                            "conflicting declarations of '{name}': {} here, {} before",
                            plural(sig.params.len(), "parameter"),
                            plural(previous.params.len(), "parameter")
                        ),
                    )
                    .previous(name));
                }
                self.funcs[id.0 as usize].ty = self.types.composite(old, ty).ok_or_else(|| {
                    Error::at(token.start, format!("conflicting types for '{name}'")).previous(name)
                })?;
            }
            return Ok(id);
        }
        let id = FuncId(self.funcs.len() as u32);
        self.funcs.push(FuncInfo {
            name,
            ty,
            defined: false,
            called: false,
            inline: false,
            inline_only: true,
        });
        self.func_ids.insert(name, id);
        Ok(id)
    }

    fn function<'cache>(
        &mut self,
        ast: &mut Ast,
        token: Token,
        id: FuncId,
        params: Parameters,
        mut cache: Option<&mut Cache<'cache>>,
    ) -> Result<Definition<'a, 'cache>, Error> {
        if let Some(pos) = params.star {
            return Err(Error::at(
                pos,
                "'[*]' is only allowed in a function prototype",
            ));
        }
        let name = self.text(token);
        let info = &mut self.funcs[id.0 as usize];
        if info.defined {
            self.bump()?;
            return Err(Error::at(token.start, format!("redefinition of '{name}'")).previous(name));
        }
        info.defined = true;
        let sig = self.types.signature(info.ty);
        self.return_ty = sig.result;
        self.variadic = sig.variadic;
        self.last_param = params.last.map(|param| self.text(param));
        if let Some(cache) = &mut cache {
            use crate::stats::Metric;
            let hit = Metric::BodyCheck.time_without(&[Metric::Refill], || {
                cache.begin_body(
                    &mut self.lexer,
                    name,
                    self.data.bytes.len(),
                    |function, symbol| {
                        if function {
                            self.func_ids.get(symbol).copied().map(DataRef::Function)
                        } else {
                            self.globals.get(symbol).map(|&(_, target)| target)
                        }
                    },
                )
            })?;
            if let Some(hit) = hit {
                self.data.bytes.extend_from_slice(hit.literals);
                self.bump()?;
                for callee in hit.called() {
                    self.funcs[callee.0 as usize].called = true;
                }
                self.pop_scope();
                return Ok(Definition::Cached(id, hit));
            }
        }
        // The result type is known only after the whole declarator has
        // been read. A hidden pointer can shift even named stack arguments.
        let abi = self.types.abi(self.return_ty, token.start)?;
        let slot = if abi.memory() {
            self.reserve(8, 8, token.start)?
        } else {
            0
        };
        let result = ResultValue { abi, slot };
        let mut registers = Vec::new();
        let mut bounds = params.bounds;
        let stack_args = self.parameter_slots(params.bindings, result, &mut registers)?;
        if !bounds.is_empty() {
            // Parameter locations depend on the result ABI and are only
            // known after the entire declarator has been parsed.
            for expr in ast.exprs_mut() {
                if let Expr::Local(slot, _) = expr {
                    // Nested prototypes can leave unused expressions
                    // referring to parameters that are out of scope.
                    if *slot > 0 {
                        if let Some(param) = self.locals.get(*slot as usize - 1) {
                            *slot = param.slot;
                        }
                    }
                }
            }
        }
        self.bump()?;
        if let Some(lints) = &mut self.lints {
            lints.function_body();
        }
        let va_save = if self.variadic {
            Some(self.reserve(176, 16, token.start)?)
        } else {
            None
        };
        self.function_name = Some((name, None));
        self.begin_labels();
        let offset = self.data.bytes.len();
        let storage = (self.data.bss, self.data.align, self.data.pointers.len());
        if cache.is_some() {
            let effects = self.effects.get_or_insert_default();
            effects.called.clear();
            effects.declares = false;
        }
        let mut body = self.block_items(ast)?;
        if self.lints.is_some() {
            self.lint_return(ast, name, body);
        }
        if self.debug {
            ast.positions.function = Some((token.start, self.tok.start));
        }
        if !bounds.is_empty() {
            bounds.extend_from_slice(ast.stmt_list(body));
            body = ast.add_stmt_list(&bounds);
        }
        if let Some(cache) = cache {
            let effects = self.effects.as_ref().unwrap();
            let only_literals = !effects.declares
                && storage == (self.data.bss, self.data.align, self.data.pointers.len());
            cache.end_body(
                &mut self.lexer,
                only_literals.then_some((offset, &self.data.bytes[offset..])),
                effects
                    .called
                    .iter()
                    .map(|id| self.funcs[id.0 as usize].name),
            );
        }
        self.bump()?;
        self.finish_labels(ast)?;
        if self.lints.is_some() {
            self.lint_labels();
        }
        self.function_name = None;
        self.pop_scope();
        Ok(Definition::Parsed(Function {
            id,
            name,
            params: registers,
            result,
            va_save,
            stack_args,
            frame_size: self.frame_max.next_multiple_of(16),
            body,
        }))
    }

    fn parameter_slots(
        &mut self,
        bindings: Vec<(Ty, u32, Option<usize>)>,
        result: ResultValue,
        registers: &mut Vec<(Slot, Width)>,
    ) -> Result<u32, Error> {
        let mut regs = Registers::arguments(result);
        let mut stack_args = 0u32;
        if result.abi.memory() {
            registers.push((result.slot, Width::Pointer));
        }
        for (ty, pos, local) in bindings {
            let abi = self.types.abi(ty, pos)?;
            let bytes = abi.width.words() * 8;
            let slot = if regs.allocate(abi).is_some() {
                let slot = if matches!(abi.width, Width::Block(_)) {
                    self.reserve(bytes, self.types[ty].align.max(8), pos)?
                } else {
                    self.new_slot(ty, pos)?
                };
                for (i, part) in abi.parts().enumerate() {
                    registers.push((slot + i as Slot * 8, part));
                }
                slot
            } else {
                if abi.align16 {
                    stack_args = stack_args.next_multiple_of(16);
                }
                let slot = 16 + stack_args;
                stack_args = stack_args
                    .checked_add(bytes)
                    .filter(|&n| n <= i32::MAX as u32 - 16)
                    .ok_or_else(|| Error::at(pos, "too many parameters"))?;
                slot as Slot
            };
            if let Some(i) = local {
                self.locals[i].slot = slot;
            }
        }
        Ok(stack_args)
    }

    pub(super) fn type_name(&mut self, ast: &mut Ast) -> Result<Ty, Error> {
        self.abstract_type(ast, Declarator::TypeName)
    }

    pub(super) fn runtime_type(&mut self, ast: &mut Ast) -> Result<Ty, Error> {
        self.abstract_type(ast, Declarator::RuntimeType)
    }

    fn abstract_type(&mut self, ast: &mut Ast, mut context: Declarator) -> Result<Ty, Error> {
        let base = self.specifier(ast)?;
        let undefined = self.undefined_enum;
        let (name, ty) = self.derived(ast, base, &mut context)?;
        if let Some(name) = name {
            return Err(Error::at(name.start, "unexpected identifier in type name"));
        }
        self.check_enum(undefined, ty)?;
        Ok(ty)
    }

    pub(super) fn member_declarator(
        &mut self,
        ast: &mut Ast,
        base: Ty,
    ) -> Result<(Option<Token>, Ty), Error> {
        let (name, ty) = self.derived(ast, base, &mut Declarator::Member)?;
        if self.types.variably_modified(ty) {
            return Err(Error::at(
                name.unwrap_or(self.tok).start,
                "variably modified record member",
            ));
        }
        Ok((name, ty))
    }

    fn derived(
        &mut self,
        ast: &mut Ast,
        mut ty: Ty,
        context: &mut Declarator,
    ) -> Result<(Option<Token>, Ty), Error> {
        let base = self.declarators.parts.len();
        let origin = self.origin;
        let enums = self.enum_parameters;
        // Only a definition evaluates parameter bounds. Wait for the
        // complete declarator, including any surrounding parentheses.
        let name = if matches!(context, Declarator::External(_)) {
            self.maybe_evaluated(|parser| {
                let name = parser.declarator_parts(ast, base, context)?;
                Ok((name, parser.tok.kind == TokenKind::LBrace))
            })?
        } else {
            self.declarator_parts(ast, base, context)?
        };
        if matches!(context, Declarator::External(Some(_))) && self.tok.kind != TokenKind::LBrace {
            self.pop_scope();
        }
        while self.declarators.parts.len() > base {
            let part = self.declarators.parts.pop().unwrap();
            ty = match part {
                Derived::Pointer(star) => {
                    let mut pointer = self.types.pointer(ty);
                    if let Some(pos) = star.atomic {
                        pointer = self.types.atomic(pointer, pos)?;
                    }
                    if star.quals == Quals::NONE {
                        pointer
                    } else {
                        self.qualify(pointer, star.quals, star.pos)?
                    }
                }
                Derived::Unspecified(pos) => {
                    if !matches!(self.types[ty].kind, Kind::Vla(..)) {
                        self.types[ty].stride(pos)?;
                    }
                    self.types.vla(ty, 0)
                }
                Derived::Runtime(count, pos) => self.runtime_array(ast, ty, count, pos)?,
                Derived::Array(Some(n), pos)
                    if matches!(self.types[ty].kind, Kind::Vla(..))
                        && matches!(
                            context,
                            Declarator::Local | Declarator::RuntimeType | Declarator::Parameter(..)
                        ) =>
                {
                    let count = ast.add_expr(Expr::Number(n.into(), Width::ULong));
                    self.runtime_array(ast, ty, count, pos)?
                }
                Derived::Array(None, _)
                    if matches!(context, Declarator::Parameter(..))
                        && self.declarators.parts.len() == base
                        && matches!(self.types[ty].kind, Kind::Vla(..)) =>
                {
                    self.types.pointer(ty)
                }
                Derived::Array(count, pos) => {
                    if matches!(self.types[ty].kind, Kind::Function(_)) {
                        return Err(Error::at(pos, "array elements cannot have function type"));
                    }
                    self.types.array(ty, count, pos)?
                }
                Derived::Function(param_start, variadic, pos) => {
                    // Like gcc, ignore the qualifiers of the result. It is
                    // a value and has none (C11 DR 423).
                    let ty = ty.unqualified();
                    let pos = name.map_or(pos, |token| token.start);
                    match self.types[ty].kind {
                        Kind::Array(..) | Kind::Vla(..) => {
                            return Err(Error::at(pos, "a function cannot return an array"));
                        }
                        Kind::Function(_) => {
                            return Err(Error::at(pos, "a function cannot return a function"));
                        }
                        _ if self.types.variably_modified(ty) => {
                            return Err(Error::at(pos, "variably modified function result"));
                        }
                        Kind::Struct(_) if self.types.flexible(ty) => {
                            return Err(Error::at(
                                pos,
                                "cannot return a record with a flexible array member",
                            ));
                        }
                        _ => {
                            let list = &mut self.declarators.params;
                            let function = self.types.function(&list[param_start..], ty, variadic);
                            list.truncate(param_start);
                            function
                        }
                    }
                }
            };
        }
        // Parameters and array bounds can name other types.
        self.origin = match origin {
            Origin::Plain if self.enum_parameters != enums => Origin::Unknown,
            _ => origin,
        };
        Ok((name, ty))
    }

    fn parameter_list(
        &mut self,
        ast: &mut Ast,
        base: usize,
        context: &mut Declarator,
        start: u32,
    ) -> Result<(), Error> {
        let definition =
            self.declarators.parts.len() == base && matches!(context, Declarator::External(_));
        if definition {
            return self.parameters(ast, Some(context), start);
        }
        self.maybe_evaluated(|parser| {
            parser.parameters(ast, None, start)?;
            Ok(((), false))
        })
    }

    fn parameters(
        &mut self,
        ast: &mut Ast,
        definition: Option<&mut Declarator>,
        start: u32,
    ) -> Result<(), Error> {
        self.enter()?;
        self.push_scope();
        self.frame_used = 0;
        let param_start = self.declarators.params.len();
        let pending = self.pending_stmts.len();
        let mut params = Parameters::default();
        let mut variadic = false;
        if self.tok.kind != TokenKind::RParen {
            loop {
                let pos = self.tok.start;
                let register = self.eat(TokenKind::KwRegister)?;
                if !self.starts_type() {
                    return Err(self.unexpected("a parameter type"));
                }
                let base = self.specifier(ast)?;
                let mut parameter = Declarator::Parameter(None, Quals::NONE);
                let (param, ty) = self.derived(ast, base, &mut parameter)?;
                if self.origin != Origin::Plain {
                    self.enum_parameters += 1;
                }
                let Declarator::Parameter(star, quals) = parameter else {
                    unreachable!()
                };
                params.star = star.or(params.star);
                if ty.unqualified() == Ty::VOID {
                    if register {
                        return Err(Error::at(pos, "'void' parameter cannot be 'register'"));
                    }
                    if self.declarators.params.len() == param_start
                        && param.is_none()
                        && self.tok.kind == TokenKind::RParen
                    {
                        if ty != Ty::VOID {
                            return Err(Error::at(pos, "'void' parameter cannot be qualified"));
                        }
                        break;
                    }
                    return Err(Error::at(
                        pos,
                        "'void' must be the only parameter and have no name",
                    ));
                }
                let declared = self.types.decay(ty);
                let declared = self.types.qualified(declared, quals);
                // Only the variable is qualified, not the type of the
                // function (C11 6.7.6.3).
                let ty = declared.unqualified();
                if self.types.flexible(ty) {
                    return Err(Error::at(pos, "unsupported record parameter layout"));
                }
                let local = if let Some(token) = param {
                    if self.lints.is_some() {
                        self.lint_parameter(pos);
                    }
                    self.add_name(token, self.locals.len() as Slot + 1, declared, true)?;
                    Some(self.locals.len() - 1)
                } else {
                    None
                };
                if definition.is_some() {
                    params.bindings.push((ty, pos, local));
                }
                params.last = param;
                self.declarators.params.push(ty);
                if !self.eat(TokenKind::Comma)? {
                    break;
                }
                if self.eat(TokenKind::Ellipsis)? {
                    variadic = true;
                    break;
                }
            }
        }
        if self.lints.is_some() {
            self.lint_parameters(start);
        }
        self.expect(TokenKind::RParen, "')'")?;
        self.depth -= 1;
        if let Some(context) = definition {
            params.bounds = self.pending_stmts.split_off(pending);
            *context = Declarator::External(Some(params));
        } else {
            self.pop_scope();
        }
        self.declarators
            .parts
            .push(Derived::Function(param_start, variadic, start));
        Ok(())
    }

    fn declarator_parts(
        &mut self,
        ast: &mut Ast,
        base: usize,
        context: &mut Declarator,
    ) -> Result<Option<Token>, Error> {
        let first_star = self.declarators.stars.len();
        while self.tok.kind == TokenKind::Star {
            let mut star = Star {
                quals: Quals::NONE,
                pos: self.bump()?.start,
                atomic: None,
            };
            loop {
                if self.tok.kind == TokenKind::KwAtomic {
                    star.atomic = Some(self.bump()?.start);
                    continue;
                }
                let Some(quals) = qualifier(self.tok.kind) else {
                    break;
                };
                star.quals |= quals;
                let token = self.bump()?;
                if quals == Quals::RESTRICT {
                    star.pos = token.start;
                }
            }
            self.declarators.stars.push(star);
        }

        let name = if self.tok.kind == TokenKind::LParen {
            let start = self.bump()?.start;
            // In an abstract declarator `(int)` is a parameter list but
            // `(*)` groups a pointer. A typedef name counts as a type here.
            if matches!(
                context,
                Declarator::TypeName | Declarator::RuntimeType | Declarator::Parameter(..)
            ) && (matches!(self.tok.kind, TokenKind::RParen | TokenKind::KwRegister)
                || self.starts_type())
            {
                self.parameter_list(ast, base, context, start)?;
                None
            } else {
                self.enter()?;
                let name = self.declarator_parts(ast, base, context)?;
                self.expect(TokenKind::RParen, "')'")?;
                self.depth -= 1;
                name
            }
        } else if self.tok.kind == TokenKind::Ident {
            Some(self.bump()?)
        } else {
            None
        };

        loop {
            if self.tok.kind == TokenKind::LParen {
                let start = self.bump()?.start;
                self.parameter_list(ast, base, context, start)?;
                continue;
            }
            if !self.eat(TokenKind::LBracket)? {
                break;
            }
            let outermost = self.declarators.parts.len() == base;
            let mut minimum = false;
            if let (true, Declarator::Parameter(_, quals)) = (outermost, &mut *context) {
                loop {
                    match (self.tok.kind, qualifier(self.tok.kind)) {
                        (TokenKind::KwStatic, _) if !minimum => minimum = true,
                        (_, Some(more)) => *quals |= more,
                        _ => break,
                    }
                    self.bump()?;
                }
            }
            let pos = self.tok.start;
            if let Declarator::Parameter(star, _) = context {
                if !minimum
                    && self.tok.kind == TokenKind::Star
                    && self.peek_kind()? == TokenKind::RBracket
                {
                    *star = Some(pos);
                    self.bump()?;
                    self.bump()?;
                    // A prototype carries the element type but no executable bounds.
                    self.declarators.parts.push(Derived::Unspecified(pos));
                    continue;
                }
            }
            let count = if !minimum && self.tok.kind == TokenKind::RBracket {
                None
            } else {
                let mut bound = self.assignment(ast)?;
                bound.ty = self.types.plain(bound.ty);
                if !bound.ty.integer() {
                    return Err(Error::at(pos, "array bound must have integer type"));
                }
                match constants::integer(ast, bound.id) {
                    None if matches!(context, Declarator::Local | Declarator::Parameter(..))
                        || matches!(context, Declarator::RuntimeType)
                            && !self.scopes.is_empty() =>
                    {
                        let count = self.convert(ast, Ty::ULONG, bound, pos)?;
                        self.expect(TokenKind::RBracket, "']'")?;
                        self.declarators.parts.push(Derived::Runtime(count.id, pos));
                        continue;
                    }
                    Some(n) if n > u32::MAX as i128 => {
                        return Err(Error::at(pos, "array is too large"));
                    }
                    Some(n) if n > 0 => Some(n as u32),
                    Some(0) if outermost && matches!(context, Declarator::Member) => Some(0),
                    _ => {
                        return Err(Error::at(
                            pos,
                            "array bound must be a positive integer constant",
                        ));
                    }
                }
            };
            self.expect(TokenKind::RBracket, "']'")?;
            self.declarators.parts.push(Derived::Array(count, pos));
        }
        // The last star is closest to the name.
        while self.declarators.stars.len() > first_star {
            let star = self.declarators.stars.pop().unwrap();
            self.declarators.parts.push(Derived::Pointer(star));
        }
        Ok(name)
    }

    fn bind_external(&mut self, token: Token, data: DataRef, ty: Ty) -> Result<(), Error> {
        // Even a block-scope prototype can change the composite type
        // or symbol numbering seen by later functions.
        if let Some(effects) = &mut self.effects {
            effects.declares = true;
        }
        let first = self.scopes.last().expect("a block is open").locals_len;
        let name = self.text(token);
        if let Some(old) = self.locals[first..].iter_mut().find(|l| l.name == name) {
            // Compatible redeclarations are permitted in the same block.
            if old.data == Some(data) {
                old.ty = ty;
                return Ok(());
            }
        }
        self.add_static(token, data, ty)
    }

    pub(super) fn declaration(&mut self, ast: &mut Ast) -> Result<StmtId, Error> {
        let start = self.tok.start;
        let mut storage = Storage::default();
        if let Some(lints) = &mut self.lints {
            lints.start(self.tok.start);
        }
        let base = self.specifiers(ast, Some(&mut storage))?;
        let undefined = self.undefined_enum;
        let origin = self.origin;
        let typedef = storage.class == Some(TokenKind::KwTypedef);
        let external = storage.class == Some(TokenKind::KwExtern);
        let persistent = storage.class == Some(TokenKind::KwStatic);
        if persistent {
            if let Some(effects) = &mut self.effects {
                effects.declares = true;
            }
        }
        if storage.class.is_none()
            && storage.function_specifier().is_none()
            && self.tag_only(base)?
        {
            return Ok(ast.add_stmt(Stmt::Empty));
        }
        let bottom = self.pending_stmts.len();
        if storage.auto_type {
            self.auto_type(ast, &storage, base.quals())?;
            return self.finish_declaration(ast, bottom, start);
        }
        loop {
            self.origin = origin;
            let (token, ty) = self.derived(ast, base, &mut Declarator::Local)?;
            let token = token.ok_or_else(|| self.unexpected("a variable name"))?;
            if self.lints.is_some() {
                self.lint_local(token);
            }
            if self.types.variably_modified(ty) {
                if self.in_stmt_expr {
                    return Err(Error::at(
                        token.start,
                        "variable length declaration in statement expression",
                    ));
                }
                if persistent || external {
                    return Err(Error::at(
                        token.start,
                        "variable length array requires automatic storage",
                    ));
                }
                if typedef || !matches!(self.types[ty].kind, Kind::Vla(..)) {
                    self.vlas.enter(None);
                }
            }
            storage.check_function(
                matches!(self.types[ty].kind, Kind::Function(_)),
                token.start,
            )?;
            if typedef {
                self.add_typedef(token, ty)?;
            } else if matches!(self.types[ty].kind, Kind::Function(_)) {
                if persistent {
                    return Err(Error::at(
                        token.start,
                        "block-scope function cannot be static",
                    ));
                }
                let name = self.text(token);
                if !self.func_ids.contains_key(name) {
                    self.block_only.insert(name);
                }
                let id = self.declare_function(token, ty)?;
                self.bind_external(token, DataRef::Function(id), ty)?;
            } else if external {
                if self.tok.kind == TokenKind::Assign {
                    return Err(Error::at(
                        self.tok.start,
                        "block-scope extern cannot have an initializer",
                    ));
                }
                let name = self.text(token);
                if !self.globals.contains_key(name) {
                    self.block_only.insert(name);
                }
                let align = self.object_alignment(ast, STATIC_ALIGNMENT)?;
                self.global_alignment(token, align)?;
                self.check_thread(token, storage.thread)?;
                self.declare_object(token, ty, false, storage.thread)?;
                let (ty, data) = self.globals[name];
                self.bind_external(token, data, ty)?;
            } else if let Kind::Vla(_, size) = self.types[ty].kind {
                self.allocate_vla(ast, token, ty, size)?;
            } else {
                let max = if persistent { STATIC_ALIGNMENT } else { 16 };
                self.check_enum(undefined, ty)?;
                let align = self.object_alignment(ast, max)?;
                if !storage.thread {
                    self.object(ast, Some(token), ty, token.start, persistent, align)?;
                } else if persistent {
                    self.thread_static(ast, token, ty, align)?;
                } else {
                    return Err(Error::at(
                        token.start,
                        "a thread-local object in a block must be static or extern",
                    ));
                }
            }
            if !self.eat(TokenKind::Comma)? {
                break;
            }
        }
        self.finish_declaration(ast, bottom, start)
    }

    // GNU C: the variable takes the type of its initializer. Its scope only
    // starts after the initializer, which can name an outer variable.
    fn auto_type(&mut self, ast: &mut Ast, storage: &Storage, quals: Quals) -> Result<(), Error> {
        if storage.class.is_some() || storage.function_specifier().is_some() {
            return Err(Error::at(
                self.tok.start,
                "__auto_type requires an automatic variable",
            ));
        }
        let token = self.expect(TokenKind::Ident, "a variable name")?;
        self.expect(TokenKind::Assign, "'='")?;
        let pos = self.tok.start;
        let value = self.assignment(ast)?;
        let ty = self.types.decay(value.ty);
        if value.bitfield.is_some()
            || ty == Ty::VOID
            || matches!(self.types[ty].kind, Kind::Atomic(..))
            || self.types.variably_modified(ty)
        {
            return Err(Error::at(pos, "invalid initializer for __auto_type"));
        }
        let value = self.convert(ast, ty, value, pos)?;
        let slot = self.new_slot(ty, pos)?;
        self.local_store(ast, slot, self.types[ty].width(), value.id);
        self.origin = Origin::Unknown;
        self.add_local(token, slot, ty.with(quals))
    }

    fn finish_declaration(
        &mut self,
        ast: &mut Ast,
        bottom: usize,
        start: u32,
    ) -> Result<StmtId, Error> {
        self.expect(TokenKind::Semi, "';'")?;
        let stmt = match self.pending_stmts[bottom..] {
            [] => ast.add_stmt(Stmt::Empty),
            [only] => only,
            ref several => {
                let list = ast.add_stmt_list(several);
                ast.add_stmt(Stmt::Block(list))
            }
        };
        self.pending_stmts.truncate(bottom);
        if self.debug {
            ast.positions.set_stmt(stmt, Some(start));
        }
        Ok(stmt)
    }

    /// The type of each element of a string, or of a u or U constant.
    pub(super) fn literal_element(&self, token: Token) -> Ty {
        match self.lexer.bytes(token) {
            [b'L', ..] => Ty::INT,
            [b'U', ..] => Ty::UINT,
            [b'u', b'\'' | b'"', ..] => Ty::USHORT,
            _ => Ty::CHAR,
        }
    }

    fn wide_string(&mut self, element: Ty, count: Option<u32>) -> Result<(DataRef, u32), Error> {
        let pos = self.tok.start;
        let size = self.types[element].size as usize;
        self.data.align = self.data.align.max(size as u32);
        let start = self.data.bytes.len().next_multiple_of(size);
        self.data.bytes.resize(start, 0);
        while self.tok.kind == TokenKind::StringLiteral {
            let token = self.bump()?;
            let bytes = self.lexer.bytes(token);
            let next = self.literal_element(token);
            let mut push = |unit: u32| {
                self.data
                    .bytes
                    .extend_from_slice(&unit.to_le_bytes()[..size]);
            };
            if next == element {
                decode_wide(bytes, token, push)?;
            } else if bytes[0] == b'"' {
                // A plain string takes the prefix of the first one.
                let prefix: &[u8] = if size == 2 { b"u" } else { b"L" };
                let start = token.start.wrapping_sub(1);
                let token = Token { start, ..token };
                decode_wide(&[prefix, bytes].concat(), token, &mut push)?;
            } else {
                return Err(mixed_strings(token.start));
            }
        }
        let count = count.map_or(usize::MAX, |n| n as usize * size);
        let len = self.data.bytes.len() - start;
        if len > count {
            return Err(Error::at(pos, "string is too long for its array"));
        }
        let size = if count == usize::MAX {
            len + size
        } else {
            count
        };
        if start + size > i32::MAX as usize || size - len > 64 << 20 {
            return Err(Error::at(pos, "static storage is too large"));
        }
        self.data.bytes.resize(start + size, 0);
        Ok((DataRef::Bytes(start as u32), size as u32))
    }

    /// Stores adjacent string literals, and returns their size in bytes.
    pub(super) fn string(&mut self, count: Option<u32>) -> Result<(DataRef, u32), Error> {
        let pos = self.tok.start;
        let element = self.literal_element(self.tok);
        if element != Ty::CHAR {
            return self.wide_string(element, count);
        }
        let start = self.data.bytes.len();
        while self.tok.kind == TokenKind::StringLiteral {
            let token = self.bump()?;
            if self.literal_element(token) != Ty::CHAR {
                return Err(mixed_strings(token.start));
            }
            decode_literal(self.lexer.bytes(token), token, |byte| {
                self.data.bytes.push(byte)
            })?;
        }
        let len = self.data.bytes.len() - start;
        // An explicitly sized char array may omit just the trailing NUL.
        let size = count.map_or(len + 1, |n| n as usize);
        if len > size {
            return Err(Error::at(pos, "string is too long for char array"));
        }
        if start + size > i32::MAX as usize {
            return Err(Error::at(pos, "static storage is too large"));
        }
        // Unlike uninitialized arrays, a padded string occupies file space.
        // Bound expansion independently of the length of the source literal.
        if size - len > 64 << 20 {
            return Err(Error::at(pos, "string padding exceeds 64 MiB"));
        }
        self.data.bytes.resize(start + size, 0);
        Ok((DataRef::Bytes(start as u32), size as u32))
    }
}

fn mixed_strings(pos: u32) -> Error {
    Error::at(
        pos,
        "a string prefix must match the first of the adjacent literals",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_prototype_does_not_leave_a_callback_type() {
        let mut headers = HeaderTypes::default();
        let mut accepts = |src: &'static [u8]| {
            let mut lexer = Lexer::new(src);
            let mut tokens = Vec::new();
            loop {
                let token = lexer.next_token().unwrap();
                if token.kind == TokenKind::Eof {
                    break;
                }
                tokens.push(token);
            }
            headers.accepts(src, 0, &tokens)
        };
        assert!(accepts(b"typedef long Existing(double);"));
        assert!(!accepts(
            b"extern int bad(int, int (*)(long), long long double);"
        ));
        assert!(accepts(b"typedef int Callback(long);"));
        assert!(accepts(b"typedef long Existing(double);"));
        assert!(accepts(b"typedef int Callback(long);"));
        assert!(!accepts(b"typedef int Callback(long, ...);"));
    }
}
