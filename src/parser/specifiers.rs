//! Declaration specifiers, scoped type names, and SysV record layout.

use super::*;

#[derive(Default)]
pub(super) struct Storage {
    pub class: Option<TokenKind>,
    pub inline: bool,
    pub auto_type: bool,
    pub thread: bool,
    pub noreturn: bool,
}

impl Storage {
    // C11 6.7.4: function specifiers do not change the function type.
    pub(super) fn function_specifier(&self) -> Option<&'static str> {
        if self.inline {
            Some("inline")
        } else if self.noreturn {
            Some("_Noreturn")
        } else {
            None
        }
    }

    pub(super) fn check_function(&self, function: bool, pos: u32) -> Result<(), Error> {
        if !function || self.class == Some(TokenKind::KwTypedef) {
            if let Some(name) = self.function_specifier() {
                return Err(Error::at(pos, format!("'{name}' requires a function")));
            }
        }
        if self.thread && (function || self.class == Some(TokenKind::KwTypedef)) {
            return Err(Error::at(pos, "'_Thread_local' requires an object"));
        }
        Ok(())
    }
}

/// Whether a type was written with an enum, apart from pointers and arrays
/// around it. The enum is an entry of `tags`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    Plain,
    Enum(usize),
    Unknown,
}

#[derive(Clone, Copy)]
pub(super) enum Meaning {
    Alias(Ty, Origin),
    Enumerator(u64, Ty),
}

struct Binding<'a> {
    name: &'a str,
    meaning: Meaning,
    depth: usize,
    previous: Option<usize>,
}

// Typedefs and enumerators share the ordinary identifier namespace.
// Index just the active bindings so a failed header probe can roll back
// in the same way as leaving a block.
#[derive(Default)]
pub(super) struct Names<'a> {
    indices: HashMap<&'a str, usize>,
    bindings: Vec<Binding<'a>>,
}

impl<'a> Names<'a> {
    pub(super) fn len(&self) -> usize {
        self.bindings.len()
    }

    /// The declarations of a name, innermost first.
    pub(super) fn find(&self, name: &str) -> impl Iterator<Item = &'a str> {
        let all = self.bindings.iter().rev().map(|b| b.name);
        all.filter(move |&other| other == name)
    }

    /// All names, or only those of types.
    pub(super) fn similar(&self, types: bool) -> impl Iterator<Item = &'a str> {
        let of_type = move |b: &&Binding| !types || matches!(b.meaning, Meaning::Alias(..));
        self.bindings.iter().filter(of_type).map(|b| b.name)
    }

    fn get(&self, name: &str) -> Option<&Binding<'a>> {
        self.indices.get(name).map(|&i| &self.bindings[i])
    }

    fn insert(&mut self, name: &'a str, meaning: Meaning, depth: usize) {
        let previous = self.indices.insert(name, self.bindings.len());
        self.bindings.push(Binding {
            name,
            meaning,
            depth,
            previous,
        });
    }

    pub(super) fn truncate(&mut self, len: usize) {
        while self.bindings.len() > len {
            let binding = self.bindings.pop().unwrap();
            if let Some(previous) = binding.previous {
                self.indices.insert(binding.name, previous);
            } else {
                self.indices.remove(binding.name);
            }
        }
    }
}

impl<'a> Parser<'a, '_> {
    pub(super) fn visible_name(&self, name: &str) -> Option<Meaning> {
        let binding = self.names.get(name)?;
        let first = self
            .scopes
            .get(binding.depth)
            .map_or(self.locals.len(), |s| s.locals_len);
        (!self.locals[first..].iter().any(|l| l.name == name)).then_some(binding.meaning)
    }

    fn alias(&self, name: &str) -> Option<Ty> {
        match self.visible_name(name)? {
            Meaning::Alias(ty, _) => Some(ty),
            _ => None,
        }
    }

    pub(super) fn local_type_or_enum(&self, name: &str) -> bool {
        self.names
            .get(name)
            .is_some_and(|b| b.depth == self.scopes.len())
    }

    fn check_name(&self, token: Token) -> Result<(), Error> {
        let name = self.text(token);
        let used = match self.scopes.last() {
            Some(s) => self.locals[s.locals_len..].iter().any(|l| l.name == name),
            None => {
                !self.block_only.contains(name)
                    && (self.globals.contains_key(name) || self.func_ids.contains_key(name))
            }
        };
        if used || self.local_type_or_enum(name) {
            return Err(Error::at(token.start, format!("redefinition of '{name}'")).previous(name));
        }
        Ok(())
    }

    pub(super) fn add_typedef(&mut self, token: Token, ty: Ty) -> Result<(), Error> {
        let name = self.text(token);
        if self.local_type_or_enum(name) && self.alias(name) == Some(ty) {
            return Ok(());
        }
        self.check_name(token)?;
        self.names
            .insert(name, Meaning::Alias(ty, self.origin), self.scopes.len());
        Ok(())
    }

    pub(super) fn is_type_token(&self) -> bool {
        use TokenKind::*;
        let t = self.tok;
        matches!(
            t.kind,
            KwInt
                | KwChar
                | KwVoid
                | KwBool
                | KwSigned
                | KwUnsigned
                | KwShort
                | KwLong
                | KwFloat
                | KwDouble
                | KwTypeof
                | KwStruct
                | KwUnion
                | KwEnum
                | KwConst
                | KwRestrict
                | KwVolatile
                | KwAtomic
                | KwVaList
        ) || t.kind == Ident
            && !self.names.bindings.is_empty()
            && self.alias(self.text(t)).is_some()
    }

    pub(super) fn starts_type(&self) -> bool {
        self.is_type_token()
            || matches!(
                self.tok.kind,
                TokenKind::KwTypedef
                    | TokenKind::KwStatic
                    | TokenKind::KwExtern
                    | TokenKind::KwInline
                    | TokenKind::KwNoreturn
                    | TokenKind::KwThread
                    | TokenKind::KwAutoType
                    | TokenKind::KwExtension
            )
    }

    pub(super) fn tag_only(&mut self, ty: Ty) -> Result<bool, Error> {
        Ok(
            (matches!(self.types[ty].kind, Kind::Struct(_)) || self.enum_specifier)
                && self.eat(TokenKind::Semi)?,
        )
    }

    pub(super) fn specifier(&mut self, ast: &mut Ast) -> Result<Ty, Error> {
        self.specifiers(ast, None)
    }

    pub(super) fn specifiers(
        &mut self,
        ast: &mut Ast,
        mut storage: Option<&mut Storage>,
    ) -> Result<Ty, Error> {
        use TokenKind::*;
        let pos = self.tok.start;
        let mut sign = None;
        let mut short = false;
        let mut longs = 0;
        let mut base = None;
        let mut named = false;
        let mut enumeration = false;
        let mut origin = Origin::Plain;
        let mut quals = Quals::NONE;
        let mut restrict = pos;
        let mut undefined = None;
        let mut atomic = None;
        let mut aligned = None;
        loop {
            match self.tok.kind {
                KwTypedef | KwExtern | KwStatic | KwInline | KwNoreturn | KwThread => {
                    let Some(storage) = storage.as_mut() else {
                        break;
                    };
                    if self.tok.kind == KwInline {
                        storage.inline = true;
                    } else if self.tok.kind == KwNoreturn {
                        storage.noreturn = true;
                    } else if self.tok.kind == KwThread {
                        storage.thread = true;
                    } else if storage.class.replace(self.tok.kind).is_some() {
                        return Err(Error::at(self.tok.start, "multiple storage classes"));
                    }
                }
                KwConst => quals |= Quals::CONST,
                KwVolatile => quals |= Quals::VOLATILE,
                KwRestrict => {
                    quals |= Quals::RESTRICT;
                    restrict = self.tok.start;
                }
                KwExtension => (),
                KwAtomic => {
                    let start = self.bump()?.start;
                    // A parenthesis always belongs to _Atomic (C11 6.7.2.4).
                    if self.tok.kind != LParen {
                        atomic = Some(start);
                        continue;
                    }
                    if base.is_some() {
                        return Err(Error::at(pos, "invalid combination of type specifiers"));
                    }
                    self.enter()?;
                    self.bump()?;
                    let ty = self.type_name(ast)?;
                    self.expect(RParen, "')'")?;
                    self.depth -= 1;
                    base = Some(self.types.atomic(ty, start)?);
                    origin = self.origin;
                    named = true;
                    continue;
                }
                KwAutoType if base.is_none() && !self.scopes.is_empty() => {
                    let Some(storage) = storage.as_mut() else {
                        break;
                    };
                    storage.auto_type = true;
                    base = Some(Ty::INT);
                    named = true;
                }
                KwSigned | KwUnsigned if sign.is_none() => sign = Some(self.tok.kind == KwUnsigned),
                KwShort if !short && longs == 0 => short = true,
                KwLong if !short && longs < 2 => longs += 1,
                KwChar | KwInt | KwBool | KwDouble | KwFloat | KwVoid | KwVaList
                    if base.is_none() =>
                {
                    base = Some(match self.tok.kind {
                        KwChar => Ty::CHAR,
                        KwInt => Ty::INT,
                        KwBool => Ty::BOOL,
                        KwFloat => Ty::FLOAT,
                        KwDouble => Ty::DOUBLE,
                        KwVoid => Ty::VOID,
                        _ => Ty::VA_LIST,
                    });
                }
                KwTypeof if base.is_none() => {
                    self.enter()?;
                    let start = self.bump()?.start;
                    self.expect(LParen, "'('")?;
                    let ty = self.maybe_evaluated(|parser| {
                        let ty = if parser.is_type_token() {
                            let ty = parser.type_name(ast)?;
                            origin = parser.origin;
                            ty
                        } else {
                            let first = parser.tok;
                            let single = first.kind == Ident && parser.peek_kind()? == RParen;
                            let expr = parser.expr(ast)?;
                            origin = match single {
                                true => parser.variable_origin(parser.text(first)),
                                false => parser.expression_origin(first.start),
                            };
                            if expr.bitfield.is_some() {
                                return Err(Error::at(start, "typeof applied to a bit-field"));
                            }
                            expr.declared()
                        };
                        if parser.types.variably_modified(ty) {
                            return Err(Error::at(
                                start,
                                "typeof of a variably modified type is not supported",
                            ));
                        }
                        Ok((ty, false))
                    })?;
                    self.expect(RParen, "')'")?;
                    self.depth -= 1;
                    base = Some(ty);
                    named = true;
                    continue;
                }
                KwStruct | KwUnion | KwEnum if base.is_none() => {
                    enumeration = self.tok.kind == KwEnum;
                    self.enter()?;
                    base = Some(if enumeration {
                        let ty = self.parse_enum(ast)?;
                        undefined = self.undefined_enum;
                        origin = self.origin;
                        ty
                    } else {
                        self.record(ast)?
                    });
                    self.depth -= 1;
                    named = true;
                    continue;
                }
                Ident if base.is_none() && sign.is_none() && !short && longs == 0 => {
                    let Some(Meaning::Alias(ty, from)) = self.visible_name(self.text(self.tok))
                    else {
                        break;
                    };
                    base = Some(ty);
                    origin = from;
                    named = true;
                }
                Ident
                    if (base.is_some() || sign.is_some() || short || longs != 0)
                        && self.text(self.tok) == "__attribute__" =>
                {
                    let start = self.tok.start;
                    let (packed, align) = self.record_attribute(ast)?;
                    if packed || aligned.is_some_and(|(old, _)| old != align) {
                        return Err(unsupported_attribute(start));
                    }
                    aligned = Some((align, start));
                    continue;
                }
                _ => break,
            }
            self.bump()?;
        }
        self.enum_specifier = enumeration;
        self.origin = origin;
        self.undefined_enum = undefined;
        let mut ty = if sign.is_none() && !short && longs == 0 {
            base.ok_or_else(|| self.unexpected("a type"))?
        } else {
            Self::sized_type(pos, base, named, (sign, short, longs))?
        };
        // Kernel headers only spell out the alignment that the type has in
        // any case. Another one would need its own type.
        if let Some((align, pos)) = aligned {
            if align != self.types[ty].align {
                return Err(unsupported_attribute(pos));
            }
        }
        if let Some(pos) = atomic {
            ty = self.types.atomic(ty, pos)?;
        }
        if quals == Quals::NONE {
            return Ok(ty);
        }
        self.qualify(ty, quals, restrict)
    }

    // C11 6.7.3 only permits restrict on a pointer to an object.
    pub(super) fn qualify(&mut self, ty: Ty, quals: Quals, pos: u32) -> Result<Ty, Error> {
        if quals.contains(Quals::RESTRICT) {
            let mut base = ty;
            while let Kind::Array(element, _) | Kind::Vla(element, _) = self.types[base].kind {
                base = element;
            }
            let plain = self.types.plain(base);
            if !matches!(self.types[plain].kind, Kind::Pointer(target)
                if !matches!(self.types[target].kind, Kind::Function(_)))
            {
                return Err(Error::at(
                    pos,
                    "'restrict' requires a pointer to an object type",
                ));
            }
        }
        Ok(self.types.qualified(ty, quals))
    }

    fn sized_type(
        pos: u32,
        base: Option<Ty>,
        named: bool,
        (sign, short, longs): (Option<bool>, bool, i32),
    ) -> Result<Ty, Error> {
        let unsigned = sign == Some(true);
        match base.unwrap_or(Ty::INT) {
            Ty::INT if !named => Ok(match (short, longs, unsigned) {
                (true, _, true) => Ty::USHORT,
                (true, _, false) => Ty::SHORT,
                (_, 0, true) => Ty::UINT,
                (_, 0, false) => Ty::INT,
                (_, 1, true) => Ty::ULONG,
                (_, 1, false) => Ty::LONG,
                (_, _, true) => Ty::ULLONG,
                (_, _, false) => Ty::LLONG,
            }),
            Ty::CHAR if !short && longs == 0 && !named => {
                Ok(if unsigned { Ty::UCHAR } else { Ty::SCHAR })
            }
            Ty::DOUBLE if longs == 1 && sign.is_none() && !named => Ok(Ty::LONG_DOUBLE),
            _ => Err(Error::at(pos, "invalid combination of type specifiers")),
        }
    }

    fn parse_enum(&mut self, ast: &mut Ast) -> Result<Ty, Error> {
        use TokenKind::*;
        self.bump()?;
        let tag = if self.tok.kind == Ident {
            Some(self.bump()?)
        } else {
            None
        };
        let definition = self.eat(LBrace)?;
        let mut forward = None;
        if let Some(t) = tag {
            let name = self.text(t);
            let start = if definition {
                self.scopes.last().map_or(0, |s| s.tags_len)
            } else {
                0
            };
            let found = self.tags[start..].iter().rposition(|e| e.0 == name);
            if let Some(index) = found.map(|i| start + i) {
                let ty = self.tags[index].1;
                forward = self.forward_enums.contains(&index).then_some(index);
                if definition && forward.is_none() || !ty.integer() {
                    return Err(Error::at(t.start, "conflicting enum tag"));
                }
                if !definition {
                    self.undefined_enum = forward.map(|_| t.start);
                    self.origin = Origin::Enum(index);
                    return Ok(ty);
                }
            } else if !definition {
                // GNU C: the type of most enums. Check it at the definition.
                self.origin = Origin::Enum(self.tags.len());
                self.forward_enums.push(self.tags.len());
                self.tags.push((name, Ty::UINT));
                self.undefined_enum = Some(t.start);
                return Ok(Ty::UINT);
            }
        } else if !definition {
            return Err(self.unexpected("an enum name or '{'"));
        }
        let mut next = (0i128, Ty::INT);
        let (mut min, mut max) = (0, 0);
        let mut members = Vec::new();
        loop {
            let token = self.expect(Ident, "an enumerator")?;
            self.check_name(token)?;
            let (n, ty) = self.enumerator_value(ast, token.start, next)?;
            min = min.min(n);
            max = max.max(n);
            if min < 0 && max > i64::MAX.into() {
                return Err(Error::at(token.start, "enum range exceeds 64 bits"));
            }
            members.push(self.names.len());
            self.names.insert(
                self.text(token),
                Meaning::Enumerator(n as u64, ty),
                self.scopes.len(),
            );
            next = (n + 1, ty);
            if !self.eat(Comma)? || self.tok.kind == RBrace {
                break;
            }
        }
        self.expect(RBrace, "'}'")?;
        let fits_int = min >= i32::MIN.into() && max <= i32::MAX.into();
        let ty = match (min < 0, fits_int) {
            (true, true) => Ty::INT,
            (true, false) => Ty::LONG,
            (false, _) if max <= u32::MAX.into() => Ty::UINT,
            (false, _) => Ty::ULONG,
        };
        // As in gcc, when any value needs more than int, all constants
        // acquire the completed enum type. An initializer may have declared
        // a nested enum, so only update this list's bindings.
        if !fits_int {
            for index in members {
                if let Meaning::Enumerator(_, member_ty) = &mut self.names.bindings[index].meaning {
                    *member_ty = ty;
                }
            }
        }
        self.origin = Origin::Enum(forward.unwrap_or(self.tags.len()));
        if let (Some(t), Some(index)) = (tag, forward) {
            self.forward_enums.retain(|&i| i != index);
            if ty != Ty::UINT {
                return Err(Error::at(
                    t.start,
                    "an enum used before its definition must have type unsigned int",
                ));
            }
        } else if tag.is_some() || self.tok.kind != Semi {
            // Without a tag, only what follows can have this type. The entry
            // tells it from other enums, and no name matches it.
            self.tags.push((tag.map_or("", |t| self.text(t)), ty));
        }
        self.undefined_enum = None;
        Ok(ty)
    }

    fn variable_origin(&self, name: &str) -> Origin {
        match self.visible_name(name) {
            // An enumerator can have the type of its enum.
            Some(Meaning::Enumerator(_, ty)) if ty != Ty::INT => return Origin::Unknown,
            Some(Meaning::Enumerator(..)) => return Origin::Plain,
            Some(Meaning::Alias(_, origin)) => return origin,
            None => {}
        }
        let global = self.globals.contains_key(name);
        let known = match self.locals.iter().rposition(|l| l.name == name) {
            Some(index) => self.enum_locals.iter().rfind(|e| e.0 == index).map(|e| e.1),
            None if global => self.enum_globals.get(name).copied(),
            None => return Origin::Unknown,
        };
        known.unwrap_or(Origin::Plain)
    }

    /// An expression from a position to the current token has a plain type
    /// if nothing that it names was written with an enum.
    fn expression_origin(&self, start: u32) -> Origin {
        let (mut seen, mut plain, mut member) = (false, true, false);
        self.lexer.between(start, self.tok.start, &mut |text, _| {
            seen = true;
            if text[0].is_ascii_alphabetic() || text[0] == b'_' || !text[0].is_ascii() {
                let name = std::str::from_utf8(text).unwrap_or_default();
                plain &= if member {
                    !self.enum_members.contains(name)
                } else {
                    self.plain_word(name)
                };
            }
            member = matches!(text, b"." | b"->");
        });
        if seen && plain {
            Origin::Plain
        } else {
            Origin::Unknown
        }
    }

    // A record is never an enum. Its tag can be joined to the words before.
    fn plain_word(&self, mut word: &str) -> bool {
        use TokenKind::*;
        loop {
            let kind = crate::lexer::word_kind(word.as_bytes());
            if kind != Ident {
                return !matches!(kind, KwEnum | KwTypeof | KwOther);
            }
            match self.variable_origin(word) {
                Origin::Plain => return true,
                Origin::Enum(_) => return false,
                Origin::Unknown => {}
            }
            if word.starts_with("struct") || word.starts_with("union") {
                return true;
            }
            let rest = word.strip_prefix("const");
            let Some(rest) = rest.or_else(|| word.strip_prefix("volatile")) else {
                return false;
            };
            word = rest;
        }
    }

    /// How many enums in scope have this type, or an integer type that it is
    /// derived from. None without such a type.
    pub(super) fn enums_of(&self, ty: Ty) -> Option<usize> {
        match self.types[ty].kind {
            Kind::Scalar(_) => {
                let ty = ty.unqualified();
                matches!(ty, Ty::INT | Ty::UINT | Ty::LONG | Ty::ULONG)
                    .then(|| self.tags.iter().filter(|tag| tag.1 == ty).count())
            }
            Kind::Pointer(inner)
            | Kind::Array(inner, _)
            | Kind::Vla(inner, _)
            | Kind::Atomic(inner, _) => self.enums_of(inner),
            Kind::Function(_) => {
                let sig = self.types.signature(ty);
                let params = sig.params.iter().map(|&param| self.enums_of(param));
                params.fold(self.enums_of(sig.result), Option::max)
            }
            Kind::Struct(_) => None,
        }
    }

    /// Only a pointer, a function or an extern object can use an enum that
    /// is not defined yet. Any other use is probably a misspelled tag.
    pub(super) fn check_enum(&self, undefined: Option<u32>, ty: Ty) -> Result<(), Error> {
        let Some(pos) = undefined else { return Ok(()) };
        let mut ty = self.types.plain(ty);
        while let Kind::Array(element, _) = self.types[ty].kind {
            ty = self.types.plain(element);
        }
        if ty == Ty::UINT {
            return Err(Error::at(pos, "this enum is not defined yet"));
        }
        Ok(())
    }

    // Before the closing brace, each enumerator that fits in int has
    // type int. Larger values keep the type of the initializer, or the
    // previous enumerator's type widened as needed for an increment.
    fn enumerator_value(
        &mut self,
        ast: &mut Ast,
        pos: u32,
        next: (i128, Ty),
    ) -> Result<(i128, Ty), Error> {
        let (n, ty) = if self.eat(TokenKind::Assign)? {
            let value = self.assignment(ast)?;
            let n = constants::integer(ast, value.id)
                .filter(|_| value.ty.integer())
                .ok_or_else(|| Error::at(pos, "enumerator must be an integer constant"))?;
            (n, value.ty)
        } else {
            next
        };
        let ty = match ty {
            _ if i32::try_from(n).is_ok() => Ty::INT,
            Ty::INT => Ty::LONG,
            Ty::UINT if n > u32::MAX.into() => Ty::ULONG,
            _ if n > u64::MAX.into() || (!ty.unsigned() && n > i64::MAX.into()) => {
                return Err(Error::at(pos, "enumerator increment exceeds 64 bits"));
            }
            _ => ty,
        };
        Ok((n, ty))
    }

    pub(super) fn static_assert(&mut self, ast: &mut Ast) -> Result<(), Error> {
        use TokenKind::*;
        let pos = self.bump()?.start;
        self.expect(LParen, "'('")?;
        let test = self.assignment(ast)?;
        let value = constants::integer(ast, test.id)
            .ok_or_else(|| Error::at(pos, "expected an integer constant expression"))?;
        self.expect(Comma, "','")?;
        let msg = self.expect(StringLiteral, "a message string")?;
        while self.eat(StringLiteral)? {}
        self.expect(RParen, "')'")?;
        self.expect(Semi, "';'")?;
        if value == 0 {
            return Err(Error::at(
                pos,
                format!("static assertion failed: {}", self.text(msg)),
            ));
        }
        Ok(())
    }

    fn record_attribute(&mut self, ast: &mut Ast) -> Result<(bool, u32), Error> {
        use TokenKind::*;
        if self.tok.kind != Ident || self.text(self.tok) != "__attribute__" {
            return Ok((false, 1));
        }
        self.bump()?;
        self.expect(LParen, "'('")?;
        self.expect(LParen, "'('")?;
        let attr = self.bump()?;
        let result = match self.text(attr) {
            "packed" | "__packed__" => (true, 1),
            "aligned" | "__aligned__" => (false, self.alignment_value(ast, 64)?),
            _ => return Err(Error::at(attr.start, "expected packed or aligned")),
        };
        self.expect(RParen, "')'")?;
        self.expect(RParen, "')'")?;
        Ok(result)
    }

    pub(super) fn alignment_value(&mut self, ast: &mut Ast, max: u32) -> Result<u32, Error> {
        self.expect(TokenKind::LParen, "'('")?;
        let pos = self.tok.start;
        let expr = self.assignment(ast)?;
        let align = constants::integer(ast, expr.id)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| n.is_power_of_two() && *n <= max)
            .ok_or_else(|| {
                Error::at(
                    pos,
                    format!("expected a power-of-two alignment up to {max}"),
                )
            })?;
        self.expect(TokenKind::RParen, "')'")?;
        Ok(align)
    }

    fn record(&mut self, ast: &mut Ast) -> Result<Ty, Error> {
        use TokenKind::*;
        let token = self.bump()?;
        let union = token.kind == KwUnion;
        let pragma = self.tok.kind == KwOther
            && self.lexer.bytes(self.tok) == crate::preprocess::PACKED
            && self.bump().is_ok();
        let (packed, requested) = self.record_attribute(ast)?;
        let pos = token.start;
        let ty = if self.tok.kind == Ident {
            let tag = self.bump()?;
            let name = self.text(tag);
            let start = if matches!(self.tok.kind, LBrace | Semi) {
                self.scopes.last().map_or(0, |s| s.tags_len)
            } else {
                0
            };
            if let Some(&(_, ty)) = self.tags[start..].iter().rev().find(|e| e.0 == name) {
                if !matches!(self.types[ty].kind, Kind::Struct(_))
                    || self.types.is_union(ty) != union
                {
                    return Err(Error::at(tag.start, "tag declared with a different kind"));
                }
                ty
            } else {
                let ty = self.types.new_struct(union);
                self.tags.push((name, ty));
                ty
            }
        } else {
            if self.tok.kind != LBrace {
                return Err(self.unexpected("a struct name or '{'"));
            }
            self.types.new_struct(union)
        };
        if !self.eat(LBrace)? {
            if requested > 1 {
                return Err(self.unexpected("an aligned record definition"));
            }
            if packed {
                return Err(self.unexpected("a packed record definition"));
            }
            return Ok(ty);
        }
        if self.types[ty].size != 0 || self.defining.contains(&ty) {
            return Err(Error::at(pos, "redefinition of struct")
                .ask(crate::diag::Question::PreviousTag(ty)));
        }
        self.defining.push(ty);
        let mut names = HashSet::default();
        let mut fields: Vec<Field<'a>> = Vec::new();
        let mut bit_field = None;
        let mut aligned_field = None;
        let mut end = 0u64;
        let mut integer_bytes = 0;
        let mut read_only = false;
        let mut align = 1;
        while !self.eat(RBrace)? {
            while self.eat(KwExtension)? {}
            if self.tok.kind == KwStaticAssert {
                self.static_assert(ast)?;
                continue;
            }
            // A marker for #pragma pack hides whether a tag follows.
            let inline_record = matches!(self.tok.kind, KwStruct | KwUnion)
                && matches!(self.peek_kind()?, LBrace | KwOther);
            let base = self.specifier(ast)?;
            let undefined = self.undefined_enum;
            let origin = self.origin;
            let anonymous = inline_record
                && self.tok.kind == Semi
                && !self.tags.iter().any(|&(_, ty)| ty == base);
            loop {
                let start = self.tok.start;
                self.origin = origin;
                let (member, field_ty) = self.member_declarator(ast, base)?;
                if let (Some(member), true) = (member, self.origin != Origin::Plain) {
                    self.enum_members.insert(self.text(member));
                }
                self.check_enum(undefined, field_ty)?;
                if !union && self.types.flexible(field_ty) {
                    return Err(Error::at(
                        start,
                        "struct member contains a flexible array member",
                    ));
                }
                read_only |= self.types.read_only(field_ty);
                let layout = self.types[field_ty];
                let (field_packed, field_align) = self.record_attribute(ast)?;
                if field_align > 1 {
                    aligned_field = Some(start);
                }
                let member_align = if field_packed {
                    1
                } else {
                    layout.align.max(field_align)
                };
                let size = if let Kind::Array(_, count @ (None | Some(0))) = layout.kind {
                    if union
                        || fields.is_empty()
                        || self.tok.kind != Semi
                        || self.peek_kind()? != RBrace
                    {
                        let kind = if count.is_none() {
                            "flexible"
                        } else {
                            "zero-length"
                        };
                        return Err(Error::at(
                            start,
                            format!("{kind} array must be the last member of a nonempty struct"),
                        ));
                    }
                    // Both tails affect alignment but contribute no storage.
                    0
                } else {
                    layout.complete_size(start)?
                };
                let unit = u64::from(size) * 8;
                let mut at = if union { 0 } else { end };
                let mut bits = None;
                let offset;
                if self.eat(Colon)? {
                    if field_packed || field_align > 1 {
                        return Err(Error::at(
                            start,
                            "layout attributes on bit-fields are not supported",
                        ));
                    }
                    bit_field.get_or_insert(start);
                    let field_ty = field_ty.unqualified();
                    let value = self.assignment(ast)?;
                    let n = constants::integer(ast, value.id)
                        .and_then(|n| u8::try_from(n).ok())
                        .filter(|&n| {
                            field_ty.integer()
                                && u64::from(n) <= unit
                                && (field_ty != Ty::BOOL || n <= 1)
                        })
                        .ok_or_else(|| Error::at(start, "invalid bit-field width"))?;
                    if n == 0 && member.is_some() {
                        return Err(Error::at(start, "named bit-field has zero width"));
                    }
                    // A field may share an allocation unit with preceding
                    // members, but cannot straddle its natural boundary.
                    if n == 0 || at % unit + u64::from(n) > unit {
                        at = at.next_multiple_of(unit);
                    }
                    offset = at / unit * u64::from(size);
                    bits = Some(BitField {
                        boolean: field_ty == Ty::BOOL,
                        bytes: size as u8,
                        shift: (at % unit) as u8,
                        bits: n,
                        signed: !field_ty.unsigned(),
                    });
                    // Unnamed nonzero fields affect the ABI even though
                    // they are omitted from member lookup and initializers.
                    if n != 0 && at < 128 {
                        let bytes = (at % 8 + u64::from(n)).div_ceil(8);
                        integer_bytes |= ((1 << bytes) - 1) << (at / 8);
                    }
                    at += u64::from(n);
                } else {
                    if member.is_none() && !anonymous {
                        return Err(self.unexpected("a variable name"));
                    }
                    at = at.next_multiple_of(u64::from(member_align) * 8);
                    offset = at / 8;
                    if offset < 16 {
                        integer_bytes |= self.types.integer_bytes(field_ty) << offset;
                    }
                    at += unit;
                }
                end = end.max(at);
                if anonymous || member.is_some() {
                    align = align.max(member_align);
                    let name = member.map_or("", |t| self.text(t));
                    let pos = member.map_or(start, |m| m.start);
                    if anonymous {
                        self.types.add_member_names(field_ty, &mut names, pos)?;
                    } else if !names.insert(name) {
                        return Err(Error::at(pos, format!("duplicate member '{name}'")));
                    }
                    fields.push(Field {
                        name,
                        ty: field_ty,
                        offset: offset as u32,
                        bits,
                    });
                }
                if end.div_ceil(8).next_multiple_of(u64::from(align)) > i32::MAX as u64 {
                    return Err(Error::at(start, "struct is too large"));
                }
                if !self.eat(Comma)? {
                    break;
                }
            }
            self.expect(Semi, "';'")?;
        }
        if fields.is_empty() {
            return Err(Error::at(pos, "a struct must have at least one member"));
        }
        self.defining.pop();
        if read_only {
            self.types.set_read_only(ty);
        }
        // The definition can complete a tag introduced by a parameter.
        if let Some(effects) = &mut self.effects {
            effects.declares = true;
        }
        // glibc places the attribute after the closing brace, Redis
        // before the tag. Only now do we know the final offsets.
        let (tail_packed, tail_align) = self.record_attribute(ast)?;
        let requested = requested.max(tail_align);
        align = align.max(requested);
        if end.div_ceil(8).next_multiple_of(u64::from(align)) > i32::MAX as u64 {
            return Err(Error::at(pos, "struct is too large"));
        }
        if tail_packed || packed || pragma {
            if let Some(start) = aligned_field {
                return Err(Error::at(
                    start,
                    "aligned fields in packed records are not supported",
                ));
            }
            if let Some(start) = bit_field {
                return Err(Error::at(
                    start,
                    "bit-fields in packed records are not supported",
                ));
            }
            self.types.define_packed(ty, fields, requested);
            return Ok(ty);
        }
        self.types.define_struct(
            ty,
            fields,
            (end.div_ceil(8) as u32).next_multiple_of(align),
            align,
            integer_bytes,
        );
        Ok(ty)
    }
}

fn unsupported_attribute(pos: u32) -> Error {
    Error::at(pos, "this attribute is not supported after a type")
}
