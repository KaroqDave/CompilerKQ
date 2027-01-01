//! Follow declaration edits from the saved history of a translation unit
//! to the names whose meaning they can change. A function body that uses
//! none of those names still compiles to the same code.
//!
//! Only accept forms whose effects are known. Anything else reports failure
//! and leaves the caller to parse, including an edit that could move data.

use crate::hash::{HashMap, HashSet};

use crate::lexer::{Lexer, TokenKind};

const MAX_EDITS: usize = 32;
const MAX_SCANS: usize = 4;

#[derive(Clone, Copy)]
struct Tok<'a> {
    kind: u8,
    text: &'a [u8],
}

impl Tok<'_> {
    fn is(&self, kinds: &[TokenKind]) -> bool {
        kinds.iter().any(|&kind| self.kind == kind as u8)
    }

    fn tagged(&self) -> bool {
        self.is(&[TokenKind::KwStruct, TokenKind::KwUnion, TokenKind::KwEnum])
    }
}

// A saved range is either raw source or a stream of expanded tokens.
fn tokens<'a>(kind: u8, mut bytes: &'a [u8], mut visit: impl FnMut(Tok<'a>)) -> Option<()> {
    use TokenKind::*;
    if kind == 0 {
        let mut lexer = Lexer::new(bytes);
        loop {
            let token = lexer.next_source_token().ok()?;
            if token.kind == Eof {
                return Some(());
            }
            visit(Tok {
                kind: token.kind as u8,
                text: lexer.bytes(token),
            });
        }
    }
    while let Some((&kind, rest)) = bytes.split_first() {
        let mut token = Tok { kind, text: &[] };
        bytes = rest;
        if token.is(&[
            Ident,
            Number,
            StringLiteral,
            CharLiteral,
            KwOther,
            Invalid,
            Redirect,
        ]) {
            let (len, rest) = bytes.split_first_chunk()?;
            (token.text, bytes) = rest.split_at_checked(u32::from_le_bytes(*len) as usize)?;
        }
        visit(token);
    }
    Some(())
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Declaration,
    // Everything before a function body.
    Function,
    // A body that later code can depend on, or anything else.
    Other,
}

// One range of the saved history. Once walked, all the names that it
// declares are known to have changed.
struct Past<'a> {
    kind: u8,
    bytes: &'a [u8],
    role: Role,
    walked: bool,
}

#[derive(Default)]
pub struct Edits<'a> {
    count: usize,
    // Names whose meaning differs between the two translation units,
    // and a filter over them.
    names: HashSet<Vec<u8>>,
    filter: u64,
    // Names whose earlier uses still need a look.
    queue: Vec<Vec<u8>>,
    history: Vec<Past<'a>>,
    // A few lookups scan the history. More of them build an index.
    lookups: usize,
    index: HashMap<&'a [u8], Vec<u32>>,
    indexed: usize,
    // Tags known to be visible at file scope.
    tags: HashSet<Vec<u8>>,
}

fn filter_bit(name: &[u8]) -> u64 {
    let (first, last) = (name[0], name[name.len() - 1]);
    let sum = usize::from(first) * 7 + usize::from(last) * 3 + name.len();
    1 << (sum % 64)
}

impl<'a> Edits<'a> {
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn changed(&self, name: &[u8]) -> bool {
        self.filter & filter_bit(name) != 0 && self.names.contains(name)
    }

    /// Whether saved input uses a changed name, or can't be read.
    pub fn referenced(&self, input: &[u8]) -> bool {
        input
            .split_first()
            .is_some_and(|(&kind, bytes)| self.uses(kind, bytes) != Some(false))
    }

    fn uses(&self, kind: u8, bytes: &[u8]) -> Option<bool> {
        if self.names.is_empty() {
            return Some(false);
        }
        let mut found = false;
        tokens(kind, bytes, |t| {
            found |= t.is(&[TokenKind::Ident]) && self.changed(t.text);
        })?;
        Some(found)
    }

    /// Remember a record that both translation units share.
    pub fn retain(&mut self, record: &'a [u8]) -> Option<()> {
        match record.first()? {
            0 => {
                let ranges = Ranges::read(record)?;
                self.push(ranges.kind, ranges.prefix, Role::Other);
                for item in ranges.items {
                    self.push(ranges.kind, item, Role::Declaration);
                }
                self.push(ranges.kind, ranges.signature, Role::Function);
            }
            1 => {
                let mut rest = &record[1..];
                super::cache::read_slice(&mut rest)?;
                let (&kind, bytes) = rest.split_first()?;
                if self.uses(kind, bytes)? {
                    return None;
                }
                self.push(kind, bytes, Role::Other);
            }
            _ => (),
        }
        Some(())
    }

    fn push(&mut self, kind: u8, bytes: &'a [u8], role: Role) {
        if !bytes.is_empty() {
            self.history.push(Past {
                kind,
                bytes,
                role,
                walked: false,
            });
        }
    }

    /// Compare the next record of both translation units. `None` means
    /// that nothing after this point can be reused without parsing.
    pub fn compare(&mut self, old: &'a [u8], new: &[u8]) -> Option<()> {
        if old.first() != Some(&0) {
            // String literals and bodies with static data must match.
            if old != new {
                return None;
            }
            return self.retain(old);
        }
        let (a, b) = (Ranges::read(old)?, Ranges::read(new)?);
        if a.kind != b.kind || a.prefix != b.prefix || self.uses(a.kind, a.prefix)? {
            return None;
        }
        self.push(a.kind, a.prefix, Role::Other);
        let (mut left, mut right) = (&a.items[..], &b.items[..]);
        while !left.is_empty() || !right.is_empty() {
            if left.first() == right.first() {
                if self.uses(a.kind, left[0])? {
                    self.declared(a.kind, left[0], Role::Declaration)?;
                }
                self.push(a.kind, left[0], Role::Declaration);
                left = &left[1..];
                right = &right[1..];
                continue;
            }
            // Bound the lookahead on large, unrelated edits.
            self.count += 1;
            if self.count > MAX_EDITS {
                return None;
            }
            if let Some((head, tail)) = left.split_first().filter(|(h, _)| !right.contains(h)) {
                self.declared(a.kind, head, Role::Declaration)?;
                self.push(a.kind, head, Role::Declaration);
                left = tail;
            } else if let Some((head, tail)) =
                right.split_first().filter(|(h, _)| !left.contains(h))
            {
                self.declared(a.kind, head, Role::Declaration)?;
                right = tail;
            } else {
                return None;
            }
        }
        if a.signature != b.signature {
            self.count += 1;
            self.declared(a.kind, a.signature, Role::Function)?;
            self.declared(a.kind, b.signature, Role::Function)?;
        } else if self.uses(a.kind, a.signature)? {
            self.declared(a.kind, a.signature, Role::Function)?;
        }
        self.push(a.kind, a.signature, Role::Function);
        Some(())
    }

    // Mark every name that this declaration introduces, then the ones
    // that earlier declarations built from them. An incomplete record,
    // for example, may already have been the target of a pointer.
    fn declared(&mut self, kind: u8, bytes: &[u8], role: Role) -> Option<()> {
        self.walk(kind, bytes, role, false)?;
        while let Some(name) = self.queue.pop() {
            for at in self.find(&name)? {
                let past = &mut self.history[at as usize];
                if !std::mem::replace(&mut past.walked, true) {
                    let (kind, bytes, role) = (past.kind, past.bytes, past.role);
                    self.walk(kind, bytes, role, true)?;
                }
            }
        }
        Some(())
    }

    fn walk(&mut self, kind: u8, bytes: &[u8], role: Role, past: bool) -> Option<()> {
        if role == Role::Other {
            return None;
        }
        let mut list = Vec::new();
        tokens(kind, bytes, |t| list.push(t))?;
        let mut walk = Walk {
            tokens: &list,
            edits: self,
            past,
        };
        walk.declaration(role == Role::Function)?;
        walk.tokens.is_empty().then_some(())
    }

    // Find the ranges that contain an identifier.
    fn find(&mut self, name: &[u8]) -> Option<Vec<u32>> {
        self.lookups += 1;
        if self.lookups <= MAX_SCANS {
            let mut found = Vec::new();
            for (i, past) in self.history.iter().enumerate() {
                let mut used = false;
                tokens(past.kind, past.bytes, |t| {
                    used |= t.text == name && t.is(&[TokenKind::Ident]);
                })?;
                if used {
                    found.push(i as u32);
                }
            }
            return Some(found);
        }
        for (i, past) in self.history.iter().enumerate().skip(self.indexed) {
            tokens(past.kind, past.bytes, |t| {
                if t.is(&[TokenKind::Ident]) {
                    let users = self.index.entry(t.text).or_default();
                    if users.last() != Some(&(i as u32)) {
                        users.push(i as u32);
                    }
                }
            })?;
        }
        self.indexed = self.history.len();
        Some(self.index.get(name).cloned().unwrap_or_default())
    }

    fn introduce(&mut self, name: &[u8]) {
        if !self.changed(name) {
            self.filter |= filter_bit(name);
            self.names.insert(name.to_vec());
            self.queue.push(name.to_vec());
        }
    }

    // A tag that is already known at file scope refers to the earlier
    // declaration. Another one may have been local to a prototype.
    fn mention(&mut self, tag: &[u8]) -> Option<()> {
        if self.changed(tag) || self.tags.contains(tag) {
            return Some(());
        }
        for at in self.find(tag)? {
            let past = &self.history[at as usize];
            if past.role != Role::Other && at_file_scope(past.kind, past.bytes, tag)? {
                self.tags.insert(tag.to_vec());
                return Some(());
            }
        }
        self.introduce(tag);
        Some(())
    }
}

fn at_file_scope(kind: u8, bytes: &[u8], tag: &[u8]) -> Option<bool> {
    use TokenKind::*;
    let (mut parens, mut found, mut body) = (0usize, false, false);
    let mut last = Tok {
        kind: Eof as u8,
        text: &[],
    };
    tokens(kind, bytes, |t| {
        if t.is(&[LParen]) {
            parens += 1;
        } else if t.is(&[RParen]) {
            parens = parens.saturating_sub(1);
        } else if t.is(&[LBrace]) && last.is(&[RParen]) {
            // The rest is a function body.
            body = true;
        }
        found |= !body && parens == 0 && last.tagged() && t.text == tag;
        last = t;
    })?;
    Some(found)
}

struct Walk<'t, 'e, 'a> {
    tokens: &'t [Tok<'t>],
    edits: &'e mut Edits<'a>,
    // The declaration precedes the edit, so its data can't move.
    past: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    File,
    Function,
    Member,
}

impl<'t> Walk<'t, '_, '_> {
    fn at(&self, kinds: &[TokenKind]) -> bool {
        self.tokens.first().is_some_and(|t| t.is(kinds))
    }

    fn next(&mut self) -> Option<Tok<'t>> {
        let (&first, rest) = self.tokens.split_first()?;
        self.tokens = rest;
        Some(first)
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        let found = self.at(&[kind]);
        if found {
            self.next();
        }
        found
    }

    fn expect(&mut self, kind: TokenKind) -> Option<()> {
        self.eat(kind).then_some(())
    }

    fn declaration(&mut self, function: bool) -> Option<()> {
        use TokenKind::*;
        if self.eat(Semi) {
            return Some(());
        }
        if self.at(&[KwStaticAssert]) {
            return self.assertion();
        }
        let place = if function {
            Place::Function
        } else {
            Place::File
        };
        self.specifiers(place)?;
        if !function && self.eat(Semi) {
            return Some(());
        }
        loop {
            let name = self.declarator()??;
            self.edits.introduce(name);
            self.attributes()?;
            // The linker symbol belongs to the declared name.
            if self.at(&[Redirect]) {
                self.next();
            }
            if function {
                return self.expect(LBrace);
            }
            if self.past && self.eat(Assign) {
                self.initializer()?;
            }
            if !self.eat(Comma) {
                return self.expect(Semi);
            }
        }
    }

    // An assertion introduces no name, unless it mentions a new tag.
    fn assertion(&mut self) -> Option<()> {
        self.next();
        self.expect(TokenKind::LParen)?;
        while !self.eat(TokenKind::RParen) {
            if self.at(&[TokenKind::LParen]) {
                self.group(true)?;
            } else {
                self.operand(true)?;
            }
        }
        self.expect(TokenKind::Semi)
    }

    // A new tag inside an expression would reach file scope.
    fn operand(&mut self, strings: bool) -> Option<()> {
        use TokenKind::*;
        let token = self.next()?;
        if token.tagged() {
            let tag = self.next().filter(|t| t.is(&[Ident]))?;
            return self.mention(tag.text);
        }
        let bad = token.is(&[LBrace, RBrace, Semi, KwOther, Invalid, KwTypeof])
            || (!strings && token.is(&[StringLiteral]));
        (!bad).then_some(())
    }

    // Skip a balanced group of brackets, starting at the opening one.
    fn group(&mut self, strings: bool) -> Option<()> {
        use TokenKind::*;
        let mut depth = 0usize;
        loop {
            if self.at(&[LParen, LBracket]) {
                depth += 1;
                self.next();
            } else if self.at(&[RParen, RBracket]) {
                depth -= 1;
                self.next();
                if depth == 0 {
                    return Some(());
                }
            } else {
                self.operand(strings)?;
            }
        }
    }

    // Tags in a parameter list end with it.
    fn parameters(&mut self) -> Option<()> {
        use TokenKind::*;
        let mut depth = 0usize;
        loop {
            let token = self.next()?;
            if token.is(&[LParen]) {
                depth += 1;
            } else if token.is(&[RParen]) {
                depth -= 1;
                if depth == 0 {
                    return Some(());
                }
            } else if token.is(&[LBrace, RBrace, Semi, StringLiteral, KwOther, Invalid]) {
                return None;
            }
        }
    }

    fn attributes(&mut self) -> Option<()> {
        while self
            .tokens
            .first()
            .is_some_and(|t| t.text == b"__attribute__")
        {
            self.next();
            if !self.at(&[TokenKind::LParen]) {
                return None;
            }
            self.group(true)?;
        }
        Some(())
    }

    fn mention(&mut self, tag: &[u8]) -> Option<()> {
        self.edits.mention(tag)
    }

    fn specifiers(&mut self, place: Place) -> Option<()> {
        use TokenKind::*;
        let mut typed = false;
        loop {
            self.attributes()?;
            if self.at(&[KwConst, KwVolatile, KwRestrict, KwExtension]) {
                self.next();
            } else if self.eat(KwAtomic) {
                if self.at(&[LParen]) {
                    typed = true;
                    self.group(false)?;
                }
            } else if self.at(&[KwExtern, KwTypedef, KwInline, KwNoreturn]) {
                if place == Place::Member {
                    return None;
                }
                self.next();
            } else if self.at(&[KwStatic]) {
                // Static objects move the data that follows them.
                if place != Place::Function && !self.past {
                    return None;
                }
                self.next();
            } else if self.at(&[
                KwVoid, KwChar, KwShort, KwInt, KwLong, KwSigned, KwUnsigned, KwFloat, KwDouble,
                KwBool, KwVaList,
            ]) {
                typed = true;
                self.next();
            } else if self.tokens.first().is_some_and(Tok::tagged) {
                typed = true;
                self.tag()?;
            } else if self.at(&[Ident]) && !typed {
                typed = true;
                self.next();
            } else {
                return typed.then_some(());
            }
        }
    }

    fn tag(&mut self) -> Option<()> {
        use TokenKind::*;
        let enumeration = self.next()?.is(&[KwEnum]);
        self.attributes()?;
        let name = if self.at(&[Ident]) { self.next() } else { None };
        if !self.eat(LBrace) {
            return self.mention(name?.text);
        }
        if let Some(name) = name {
            self.edits.introduce(name.text);
        }
        if enumeration {
            while !self.eat(RBrace) {
                let name = self.next().filter(|t| t.is(&[Ident]))?;
                self.edits.introduce(name.text);
                if self.eat(Assign) {
                    self.expression()?;
                }
                if !self.eat(Comma) && !self.at(&[RBrace]) {
                    return None;
                }
            }
        } else {
            while !self.eat(RBrace) {
                self.member()?;
            }
        }
        self.attributes()
    }

    fn expression(&mut self) -> Option<()> {
        use TokenKind::*;
        while !self.at(&[Comma, Semi, RBrace]) {
            if self.at(&[LParen, LBracket]) {
                self.group(false)?;
            } else {
                self.operand(false)?;
            }
        }
        Some(())
    }

    fn initializer(&mut self) -> Option<()> {
        use TokenKind::*;
        let mut depth = 0usize;
        while depth > 0 || !self.at(&[Comma, Semi]) {
            let token = self.next()?;
            if token.is(&[LParen, LBrace, LBracket]) {
                depth += 1;
            } else if token.is(&[RParen, RBrace, RBracket]) {
                depth = depth.checked_sub(1)?;
            }
        }
        Some(())
    }

    fn member(&mut self) -> Option<()> {
        use TokenKind::*;
        if self.at(&[KwStaticAssert]) {
            return self.assertion();
        }
        self.specifiers(Place::Member)?;
        while !self.eat(Semi) {
            self.declarator()?;
            if self.eat(Colon) {
                self.expression()?;
            }
            self.attributes()?;
            if !self.eat(Comma) && !self.at(&[Semi]) {
                return None;
            }
        }
        Some(())
    }

    // An unnamed bit-field has no name. Everything else must have one.
    fn declarator(&mut self) -> Option<Option<&'t [u8]>> {
        use TokenKind::*;
        while self.at(&[Star, KwConst, KwVolatile, KwRestrict, KwAtomic]) {
            self.next();
        }
        let name = if self.at(&[Ident]) {
            Some(self.next()?.text)
        } else if self.eat(LParen) {
            let name = self.declarator()?;
            self.expect(RParen)?;
            Some(name?)
        } else {
            return self.at(&[Colon]).then_some(None);
        };
        loop {
            if self.at(&[LBracket]) {
                self.group(false)?;
            } else if self.at(&[LParen]) {
                self.parameters()?;
            } else {
                return Some(name);
            }
        }
    }
}

struct Ranges<'a> {
    kind: u8,
    prefix: &'a [u8],
    items: Vec<&'a [u8]>,
    signature: &'a [u8],
}

impl<'a> Ranges<'a> {
    // Both snapshots carry the parser's declaration boundaries, so a
    // deletion is checked as strictly as an insertion.
    fn read(record: &'a [u8]) -> Option<Self> {
        let mut rest = record.strip_prefix(&[0])?;
        let mut starts = super::cache::read_slice(&mut rest)?;
        let (&kind, bytes) = rest.split_first()?;
        let mut next = || {
            let (start, rest) = starts.split_first_chunk()?;
            starts = rest;
            Some(usize::from_le_bytes(*start))
        };
        let mut start = next()?;
        let prefix = bytes.get(..start)?;
        let mut items = Vec::new();
        while let Some(end) = next() {
            items.push(bytes.get(start..end)?);
            start = end;
        }
        Some(Self {
            kind,
            prefix,
            items,
            signature: bytes.get(start..)?,
        })
    }
}
