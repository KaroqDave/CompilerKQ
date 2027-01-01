//! Macro definitions, argument substitution and rescanning (C11 6.10.3).

use crate::hash::{HashMap, HashSet};
use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::rc::Rc;
use std::sync::Arc;

use super::warn::{HINT, Hint, Notes};
use super::{Builtins, Failure, Loc, Spelling, Token, TokenKind, is_ident, tokenize};
use crate::stats::Metric;

#[derive(Default)]
pub(super) struct Macros {
    pub(super) trace: Option<crate::ripple::Trace>,
    pub(super) notes: Option<std::cell::RefCell<Notes>>,
    definitions: HashMap<Spelling, (usize, Arc<Definition>)>,
    initials: [u64; 32],
    next_id: usize,
    // Definitions made before the first line have smaller IDs than this.
    // None until then.
    predefined: Option<usize>,
    empty: Hidden,
    gnu: bool,
    undefined_builtins: HashSet<String>,
    saved: HashMap<String, Vec<Saved>>,
}

// What #pragma push_macro keeps, and whether a built-in macro of that name
// was undefined.
struct Saved {
    definition: Option<(usize, Arc<Definition>)>,
    undefined: bool,
}

pub(super) struct Definition {
    parameters: Option<Parameters>,
    body: Vec<Part>,
    system: bool,
}

// A definition means the same wherever it comes from.
impl PartialEq for Definition {
    fn eq(&self, other: &Self) -> bool {
        self.parameters == other.parameters && self.body == other.body
    }
}

impl Definition {
    // Every identifier in the replacement, unless pasting can form others.
    pub(super) fn words(&self) -> Option<impl Iterator<Item = &Spelling>> {
        (!self.body.iter().any(|part| is_paste(&part.text))).then(|| {
            self.body
                .iter()
                .filter(|part| part.kind == TokenKind::Ident)
                .map(|part| &part.text)
        })
    }

    fn attribute_fallback(&self) -> bool {
        self.body.is_empty()
            && self
                .parameters
                .as_ref()
                .is_some_and(|p| !p.variadic && p.indices.len() == 1)
    }
}

#[derive(Clone, Default, PartialEq)]
struct Parameters {
    indices: HashMap<Spelling, usize>,
    variadic: bool,
}

// Keep the spelling and internal whitespace for redefinition checks. Resolve
// parameter references once, rather than looking them up at each invocation.
#[derive(Clone, PartialEq)]
struct Part {
    kind: TokenKind,
    text: Spelling,
    space: bool,
    parameter: Option<usize>,
}

fn is_paste(text: &Spelling) -> bool {
    matches!(text.as_bytes(), b"##" | b"%:%:")
}

fn is_hash(text: &Spelling) -> bool {
    matches!(text.as_bytes(), b"#" | b"%:")
}

impl Macros {
    pub(super) fn new(gnu: bool) -> Self {
        Self {
            gnu,
            ..Self::default()
        }
    }

    pub(super) fn definition(&self, name: &Spelling) -> Option<&Arc<Definition>> {
        self.definitions.get(name).map(|(_, definition)| definition)
    }

    // Translation units that replayed the same header share definitions.
    pub(super) fn matches(&self, name: &Spelling, state: Option<&Arc<Definition>>) -> bool {
        Metric::Lookups.add(1);
        let (bucket, bit) = Self::initial(name);
        let current = if self.initials[bucket] & bit != 0 {
            self.definition(name)
        } else {
            None
        };
        match (current, state) {
            (None, None) => !self.builtin(name),
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        }
    }

    pub(super) fn restore(&mut self, name: &Spelling, definition: &Arc<Definition>) {
        let (bucket, bit) = Self::initial(name);
        self.initials[bucket] |= bit;
        self.definitions
            .insert(name.clone(), (self.next_id, definition.clone()));
        self.next_id += 1;
    }

    pub(super) fn finish_predefined(&mut self) {
        self.predefined = Some(self.next_id);
    }

    /// Returns whether the definition replaced a different predefined
    /// macro, or one from the command line. That deserves a warning.
    pub(super) fn define(
        &mut self,
        tokens: &[Token],
        loc: Loc,
        system: bool,
    ) -> Result<bool, Failure> {
        let Some((name, mut rest)) = tokens.split_first() else {
            return Err(Failure::at(loc, "expected a macro name after '#define'"));
        };
        if name.kind != TokenKind::Ident {
            return Err(Failure::at(
                name.loc,
                format!("expected a macro name, found '{}'", name.text),
            ));
        }
        if matches!(name.text.as_bytes(), b"defined" | b"__VA_ARGS__") {
            return Err(Failure::at(
                name.loc,
                format!("'{}' cannot be used as a macro name", name.text),
            ));
        }
        let parameters = match rest.first() {
            Some(t) if !t.space && t.kind == TokenKind::LParen => {
                Some(parse_parameters(&mut rest)?)
            }
            Some(t) if !t.space => {
                return Err(Failure::at(t.loc, "expected whitespace after macro name"));
            }
            _ => None,
        };
        let mut body = Vec::with_capacity(rest.len());
        for (i, t) in rest.iter().enumerate() {
            if is_paste(&t.text) && (i == 0 || i + 1 == rest.len() || is_paste(&rest[i - 1].text)) {
                return Err(Failure::at(t.loc, "'##' needs a token on both sides"));
            }
            if is_hash(&t.text)
                && parameters.as_ref().is_some_and(|params| {
                    rest.get(i + 1)
                        .is_none_or(|next| !params.indices.contains_key(&next.text))
                })
            {
                return Err(Failure::at(t.loc, "expected a macro parameter after '#'"));
            }
            let parameter = parameters
                .as_ref()
                .and_then(|p| p.indices.get(&t.text).copied());
            if t.text.as_bytes() == b"__VA_ARGS__" && parameter.is_none() {
                let message = if parameters.as_ref().is_some_and(|p| p.variadic) {
                    "use the named variadic parameter instead of '__VA_ARGS__'"
                } else {
                    "'__VA_ARGS__' requires a variadic macro"
                };
                return Err(Failure::at(t.loc, message));
            }
            body.push(Part {
                kind: t.kind,
                text: t.text.clone(),
                space: i != 0 && t.space,
                parameter,
            });
        }
        let definition = Arc::new(Definition {
            parameters,
            body,
            system,
        });
        // Unlike the other built-in macros, projects define this one.
        if self.has_include(&name.text) {
            self.undefined_builtins.insert(name.text.to_string());
        }
        let redefinition =
            || Failure::at(name.loc, format!("redefinition of macro '{}'", name.text));
        if self.builtin(&name.text) {
            return Err(redefinition());
        }
        // An unset bit rules out a macro without hashing the identifier.
        // Leave bits set on #undef: different names can share a bucket.
        let (bucket, bit) = Self::initial(&name.text);
        self.initials[bucket] |= bit;
        match self.definitions.entry(name.text.clone()) {
            // Installed headers can replace a project's fallback (Linux
            // clamps KERNEL_VERSION's patch level). User definitions still
            // go through the full compatibility check, even after #line.
            Entry::Occupied(mut old) if system => {
                old.insert((self.next_id, definition));
                self.next_id += 1;
            }
            Entry::Occupied(mut old)
                if self.predefined.is_none_or(|end| old.get().0 < end)
                    && old.get().1 != definition =>
            {
                old.insert((self.next_id, definition));
                self.next_id += 1;
                // Projects install a fallback where GNU C has no macro.
                return Ok(name.text.as_bytes() != b"__attribute__");
            }
            Entry::Occupied(old) => {
                // BusyBox and glibc spell the unused parameter x and xyz.
                // Keep C11's strict parameter-name check for other macros.
                let previous = &old.get().1;
                if previous != &definition
                    && !(name.text.as_bytes() == b"__attribute__"
                        && previous.attribute_fallback()
                        && definition.attribute_fallback())
                {
                    return Err(redefinition());
                }
            }
            Entry::Vacant(slot) => {
                slot.insert((self.next_id, definition));
                self.next_id += 1;
            }
        }
        Ok(false)
    }

    pub(super) fn undef(&mut self, name: &str) {
        self.definitions.remove(name.as_bytes());
        if self.builtin(name) || self.has_include(name) {
            self.undefined_builtins.insert(name.to_owned());
        }
    }

    pub(super) fn save(&mut self, name: &str) {
        let definition = self.definitions.get(name.as_bytes()).cloned();
        let undefined = self.undefined_builtins.contains(name);
        self.saved.entry(name.to_owned()).or_default().push(Saved {
            definition,
            undefined,
        });
    }

    /// Without a saved state this does nothing, as in gcc.
    pub(super) fn restore_saved(&mut self, name: &str) {
        let Some(saved) = self.saved.get_mut(name).and_then(Vec::pop) else {
            return;
        };
        // Keep the ID: a _Pragma can come from a replacement that has hidden
        // this name from its remaining tokens.
        if let Some(definition) = saved.definition {
            self.definitions.insert(Spelling::from(name), definition);
        } else {
            self.definitions.remove(name.as_bytes());
        }
        if saved.undefined {
            self.undefined_builtins.insert(name.to_owned());
        } else {
            self.undefined_builtins.remove(name);
        }
    }

    pub(super) fn builtin(&self, name: &str) -> bool {
        matches!(
            name,
            "__LINE__" | "__FILE__" | "__DATE__" | "__TIME__" | HINT
        ) && !self.undefined_builtins.contains(name)
    }

    pub(super) fn defined(&self, name: &str) -> bool {
        Metric::Lookups.add(1);
        self.builtin(name)
            || self.has_include(name)
            || self.definitions.contains_key(name.as_bytes())
    }

    /// Whether this is the operator of #if, which counts as a macro.
    pub(super) fn has_include(&self, name: &str) -> bool {
        name == "__has_include" && !self.undefined_builtins.contains(name)
    }

    fn initial(name: &Spelling) -> (usize, u64) {
        let bytes = name.as_bytes();
        (bytes.len() % 32, 1 << (bytes[0] % 64))
    }

    pub(super) fn expandable(&self, token: &Token) -> bool {
        if token.kind != TokenKind::Ident {
            return false;
        }
        Metric::Lookups.add(1);
        let text = &token.text;
        let (bucket, bit) = Self::initial(text);
        (self.initials[bucket] & bit != 0 && self.definitions.contains_key(text))
            || (text.as_bytes().starts_with(b"__") && self.builtin(text))
    }

    pub(super) fn expand(
        &self,
        tokens: Vec<Token>,
        builtins: &Builtins<'_>,
    ) -> Result<Vec<Token>, Failure> {
        if !tokens.iter().any(|t| self.expandable(t)) {
            return Ok(tokens);
        }
        let source = tokens.into_iter().map(|token| Item {
            token,
            hidden: self.empty.clone(),
        });
        Expansion {
            macros: self,
            builtins,
            remaining: MAX_WORK,
        }
        .rescan(source, 0)
    }

    /// Expand an #if expression. `operator` evaluates a defined or
    /// __has_include that came from a macro. It reads the operand itself,
    /// before any macro in there expands.
    pub(super) fn expand_condition(
        &self,
        tokens: Vec<Token>,
        builtins: &Builtins<'_>,
        mut operator: impl FnMut(&Token, &mut dyn FnMut() -> Option<Token>) -> Result<bool, Failure>,
    ) -> Result<Vec<Token>, Failure> {
        if !tokens.iter().any(|t| self.expandable(t)) {
            return Ok(tokens);
        }
        let mut source = tokens.into_iter().map(|token| Item {
            token,
            hidden: self.empty.clone(),
        });
        let mut expansion = Expansion {
            macros: self,
            builtins,
            remaining: MAX_WORK,
        };
        let mut state = Rescan::default();
        let mut output = Vec::with_capacity(source.len());
        while let Some(item) = expansion.next(&mut state, &mut || Ok(source.next()), 0)? {
            let mut token = item.token;
            if token.text.as_bytes() == b"defined" || self.has_include(&token.text) {
                let found = operator(&token, &mut || {
                    let item = state.pending.pop().or_else(|| state.lookahead.take());
                    item.or_else(|| source.next()).map(Token::from)
                })?;
                token.kind = TokenKind::Number;
                token.text = if found { "1" } else { "0" }.into();
            }
            output.push(token);
        }
        Ok(output)
    }
}

fn parse_parameters(tokens: &mut &[Token]) -> Result<Parameters, Failure> {
    let open = tokens[0].loc;
    *tokens = &tokens[1..];
    let mut params = Parameters::default();
    let unterminated = || Failure::at(open, "unterminated macro parameter list");
    loop {
        let (t, rest) = tokens.split_first().ok_or_else(unterminated)?;
        *tokens = rest;
        let index = params.indices.len();
        match t.text.as_ref() {
            ")" if index == 0 => break,
            "..." => {
                params.variadic = true;
                params.indices.insert(Spelling::from("__VA_ARGS__"), index);
            }
            name if is_ident(name) && name != "__VA_ARGS__" => {
                if params.indices.insert(t.text.clone(), index).is_some() {
                    return Err(Failure::at(
                        t.loc,
                        format!("duplicate macro parameter '{name}'"),
                    ));
                }
                // Linux headers use the GNU spelling `name...` in place
                // of `...` and refer to the arguments by that name.
                if tokens
                    .first()
                    .is_some_and(|t| t.kind == TokenKind::Ellipsis)
                {
                    params.variadic = true;
                    *tokens = &tokens[1..];
                }
            }
            other => {
                return Err(Failure::at(
                    t.loc,
                    format!("expected a macro parameter, found '{other}'"),
                ));
            }
        }
        let (sep, rest) = tokens.split_first().ok_or_else(unterminated)?;
        *tokens = rest;
        match sep.text.as_ref() {
            ")" => break,
            _ if params.variadic => return Err(Failure::at(sep.loc, "expected ')' after '...'")),
            "," => (),
            other => {
                return Err(Failure::at(
                    sep.loc,
                    format!("expected ',' or ')' after macro parameter, found '{other}'"),
                ));
            }
        }
    }
    Ok(params)
}

// A name skipped during a rescan stays ineligible even if passed through
// another macro. Tokens from the same replacement share their hide set.
// Directives cannot change a definition during a rescan, so its ID
// identifies the name for as long as any hide set can refer to it.
type Hidden = Rc<HideSet>;

// Most replacements hide only a few names. Keep them in the same
// allocation as the reference count.
#[derive(Clone)]
enum HideSet {
    Inline { ids: [usize; 3], len: u8 },
    Large(Vec<usize>),
}

impl std::ops::Deref for HideSet {
    type Target = [usize];

    fn deref(&self) -> &[usize] {
        match self {
            Self::Inline { ids, len } => &ids[..*len as usize],
            Self::Large(ids) => ids,
        }
    }
}

impl Default for HideSet {
    fn default() -> Self {
        Self::Inline {
            ids: [0; 3],
            len: 0,
        }
    }
}

impl HideSet {
    fn push(&mut self, id: usize) {
        match self {
            Self::Inline { ids, len } if (*len as usize) < ids.len() => {
                ids[*len as usize] = id;
                *len += 1;
            }
            Self::Inline { ids, .. } => {
                let mut all = Vec::with_capacity(ids.len() * 2);
                all.extend_from_slice(ids);
                all.push(id);
                *self = Self::Large(all);
            }
            Self::Large(ids) => ids.push(id),
        }
    }

    fn intersect(&mut self, other: &Self) {
        match self {
            Self::Inline { ids, len } => {
                let mut write = 0;
                for i in 0..*len as usize {
                    if other.contains(&ids[i]) {
                        ids[write] = ids[i];
                        write += 1;
                    }
                }
                *len = write as u8;
            }
            Self::Large(ids) => ids.retain(|id| other.contains(id)),
        }
    }
}

#[derive(Clone)]
struct Item {
    token: Token,
    hidden: Hidden,
}

impl From<Item> for Token {
    fn from(item: Item) -> Self {
        item.token
    }
}

#[derive(Default)]
struct Argument {
    omitted: bool,
    raw: Vec<Item>,
    expanded: Option<Vec<Item>>,
}

// Bound both nested argument prescans and the work of one invocation. A
// depth limit alone does not catch short chains of doubling replacements.
const MAX_DEPTH: usize = 256;
const MAX_WORK: usize = 64 << 20;

// Keep the replacement stack across requests. A function-like macro can
// consume tokens from both the stack and subsequent logical lines.
#[derive(Default)]
pub(super) struct Rescan {
    pending: Vec<Item>,
    lookahead: Option<Item>,
    space: bool,
    remaining: usize,
}

impl Rescan {
    pub fn idle(&self) -> bool {
        self.pending.is_empty() && self.lookahead.is_none()
    }

    pub fn defer(&mut self, token: Token, macros: &Macros) {
        debug_assert!(self.idle());
        self.lookahead = Some(Item {
            token,
            hidden: macros.empty.clone(),
        });
    }

    #[inline(always)]
    pub fn next(
        &mut self,
        macros: &Macros,
        builtins: &Builtins<'_>,
        mut source: impl FnMut() -> Result<Option<Token>, Failure>,
    ) -> Result<Option<Token>, Failure> {
        let mut expansion = Expansion {
            macros,
            builtins,
            remaining: self.remaining,
        };
        let item = expansion.next(
            self,
            &mut || {
                Ok(source()?.map(|token| Item {
                    token,
                    hidden: macros.empty.clone(),
                }))
            },
            0,
        )?;
        self.remaining = expansion.remaining;
        Ok(item.map(Token::from))
    }
}

struct Expansion<'a> {
    macros: &'a Macros,
    builtins: &'a Builtins<'a>,
    remaining: usize,
}

impl Expansion<'_> {
    // Declarations of a system header may still be dropped, so their
    // attributes have no reliable position.
    fn notes(&self) -> bool {
        self.macros.notes.is_some() && !self.builtins.system
    }

    /// Notes attributes that expand to nothing. In the argument of a macro
    /// the offset of the next token is not known yet, so leave tokens there.
    #[cold]
    fn hint(&self, hints: Vec<Hint>, loc: Loc, depth: usize, out: &mut Vec<Item>) {
        for hint in hints {
            let token = self.macros.hint_token(hint, loc);
            if depth == 0 {
                self.macros.record(&token, self.builtins.position);
            } else {
                out.push(Item {
                    token,
                    hidden: self.macros.empty.clone(),
                });
            }
        }
    }

    /// The tokens that # and ## may see.
    fn plain<'i>(&self, items: &'i [Item]) -> Cow<'i, [Item]> {
        if self.macros.notes.is_none() || !items.iter().any(is_hint) {
            return Cow::Borrowed(items);
        }
        let mut space = false;
        let mut plain = Vec::new();
        for item in items {
            space |= item.token.space;
            if !is_hint(item) {
                let mut item = item.clone();
                item.token.space = std::mem::take(&mut space);
                plain.push(item);
            }
        }
        Cow::Owned(plain)
    }

    // Without hints, an argument or replacement loses the blanks at both ends.
    // Its first token then takes the blank of what it replaces. Hints must not
    // bring the others back.
    fn trim(&self, items: &mut [Item]) {
        if self.macros.notes.is_none() {
            return;
        }
        for item in items.iter_mut() {
            item.token.space = false;
            if !is_hint(item) {
                break;
            }
        }
        for item in items.iter_mut().rev().take_while(|item| is_hint(item)) {
            item.token.space = false;
        }
    }

    fn charge(&mut self, loc: Loc, bytes: usize) -> Result<(), Failure> {
        self.remaining = self
            .remaining
            .checked_sub(bytes)
            .ok_or_else(|| Failure::at(loc, "macro expansion is too large"))?;
        Ok(())
    }

    // Only argument prescans recurse. Rescan replacements on the same input
    // stack: a replacement can end in a macro name whose '(' is still ahead.
    fn rescan<T: From<Item>>(
        &mut self,
        source: impl Iterator<Item = Item>,
        depth: usize,
    ) -> Result<Vec<T>, Failure> {
        let mut state = Rescan::default();
        let mut output = Vec::with_capacity(source.size_hint().0);
        let mut source = source;
        while let Some(item) = self.next(&mut state, &mut || Ok(source.next()), depth)? {
            output.push(item.into());
        }
        Ok(output)
    }

    #[inline(always)]
    fn next(
        &mut self,
        state: &mut Rescan,
        source: &mut impl FnMut() -> Result<Option<Item>, Failure>,
        depth: usize,
    ) -> Result<Option<Item>, Failure> {
        let pending = &mut state.pending;
        loop {
            let mut item = if let Some(item) = pending.pop() {
                item
            } else {
                // Argument prescans and all replacements share the budget
                // of the invocation that read the original source token.
                if depth == 0 {
                    self.remaining = MAX_WORK;
                }
                match state.lookahead.take() {
                    Some(item) => item,
                    None => match source()? {
                        Some(item) => item,
                        None => return Ok(None),
                    },
                }
            };
            item.token.space |= std::mem::take(&mut state.space);
            let name = &item.token.text;
            if item.token.kind != TokenKind::Ident {
                return Ok(Some(item));
            }
            let loc = item.token.loc;
            Metric::Lookups.add(1);
            if name.as_bytes().starts_with(b"__") && self.macros.builtin(name) {
                if name.as_bytes() == HINT.as_bytes() {
                    if depth > 0 {
                        return Ok(Some(item));
                    }
                    self.macros.record(&item.token, self.builtins.position);
                    state.space = item.token.space;
                    continue;
                }
                let _timer = (depth == 0).then(|| Metric::Expand.start());
                Metric::Expansions.add(1);
                let b = self.builtins;
                let value = match name.as_ref() {
                    "__LINE__" => (i64::from(loc.line) + b.line_delta).to_string(),
                    "__FILE__" => quoted(b.file),
                    "__DATE__" | "__TIME__" => {
                        if let Some(check) = b.validation {
                            check.clock.set(true);
                        }
                        quoted(if name.as_ref() == "__DATE__" {
                            b.date
                        } else {
                            b.time
                        })
                    }
                    _ => unreachable!(),
                };
                self.charge(loc, value.len())?;
                item.token.kind = if name.as_bytes() == b"__LINE__" {
                    TokenKind::Number
                } else {
                    TokenKind::StringLiteral
                };
                item.token.text = value.into();
                return Ok(Some(item));
            }
            let Some((id, def)) = self.macros.definitions.get(name) else {
                return Ok(Some(item));
            };
            if item.hidden.contains(id) {
                return Ok(Some(item));
            }
            if def.parameters.is_some() {
                if pending.is_empty() && state.lookahead.is_none() {
                    state.lookahead = source()?;
                }
                let next = pending.last().or(state.lookahead.as_ref());
                if next.is_none_or(|t| t.token.kind != TokenKind::LParen) {
                    if next.is_some_and(is_hint) {
                        // The '(' can still follow. Move the hint before the
                        // name, but leave its blank where it is.
                        let hint = pending.pop().or_else(|| state.lookahead.take());
                        let mut hint = hint.expect("a hint follows");
                        if pending.is_empty() {
                            state.lookahead = source()?;
                        }
                        if let Some(next) = pending.last_mut().or(state.lookahead.as_mut()) {
                            next.token.space |= hint.token.space;
                        }
                        hint.token.space = false;
                        pending.push(item);
                        pending.push(hint);
                        continue;
                    }
                    return Ok(Some(item));
                }
            }
            let _timer = (depth == 0).then(|| Metric::Expand.start());
            Metric::Expansions.add(1);
            if let Some(trace) = &self.macros.trace {
                use std::hash::{Hash, Hasher};
                let mut key = std::hash::DefaultHasher::new();
                for part in &def.body {
                    (part.text.as_bytes(), part.space, part.parameter).hash(&mut key);
                }
                trace.borrow_mut().expansion(loc, name, key.finish());
            }
            if let Some(notes) = &self.macros.notes {
                notes
                    .borrow_mut()
                    .call(loc, def.system && def.parameters.is_some());
            }
            if depth >= MAX_DEPTH || item.hidden.len() >= MAX_DEPTH {
                return Err(Failure::at(loc, "macro expansion is nested too deeply"));
            }
            self.charge(
                loc,
                size_of::<Item>() * (1 + def.body.len() + item.hidden.len()),
            )?;
            let arguments = if let Some(params) = &def.parameters {
                pending.pop().or_else(|| state.lookahead.take()); // '('
                let input = || match pending.pop() {
                    Some(item) => Ok(Some(item)),
                    None => source(),
                };
                let (args, closing) = self.arguments(input, params, &item.token)?;
                // Only expansions enclosing *both* ends of the invocation
                // remain disabled when it straddles a replacement boundary.
                Rc::make_mut(&mut item.hidden).intersect(&closing);
                args
            } else {
                Vec::new()
            };
            Rc::make_mut(&mut item.hidden).push(*id);
            let start = pending.len();
            self.substitute(def, arguments, &item, depth, pending)?;
            let replacement = &mut pending[start..];
            self.trim(replacement);
            if let Some(first) = replacement.first_mut() {
                first.token.space = item.token.space;
                replacement.reverse();
            } else {
                state.space = item.token.space;
            }
        }
    }

    fn arguments(
        &mut self,
        mut input: impl FnMut() -> Result<Option<Item>, Failure>,
        params: &Parameters,
        name: &Token,
    ) -> Result<(Vec<Argument>, Hidden), Failure> {
        let count = params.indices.len();
        let mut args = Vec::new();
        let mut current = Argument::default();
        let mut nesting = 0;
        while let Some(item) = input()? {
            self.charge(
                name.loc,
                size_of::<Item>() + item.token.text.as_bytes().len(),
            )?;
            match item.token.kind {
                TokenKind::LParen => nesting += 1,
                TokenKind::RParen if nesting == 0 => {
                    if self.macros.notes.is_some() && count < 2 && current.raw.iter().all(is_hint) {
                        current.raw.clear();
                    }
                    // F() supplies one empty argument unless F takes none.
                    if count != 0 || !args.is_empty() || !current.raw.is_empty() {
                        args.push(current);
                    }
                    // The gnu modes also take the single empty argument of a
                    // macro without other parameters as missing.
                    if self.macros.gnu && params.variadic && count == 1 && args[0].raw.is_empty() {
                        args[0].omitted = true;
                    }
                    if params.variadic && args.len() + 1 == count {
                        args.push(Argument {
                            omitted: true,
                            ..Argument::default()
                        });
                    }
                    if args.len() != count {
                        let count = count - usize::from(params.variadic);
                        let expected = if params.variadic { "at least " } else { "" };
                        let plural = if count == 1 { "" } else { "s" };
                        return Err(Failure::at(
                            name.loc,
                            format!(
                                "macro '{}' expects {expected}{count} argument{plural}, got {}",
                                name.text,
                                args.len()
                            ),
                        ));
                    }
                    return Ok((args, item.hidden));
                }
                TokenKind::RParen => nesting -= 1,
                TokenKind::Comma
                    if nesting == 0 && (!params.variadic || args.len() + 1 < count) =>
                {
                    args.push(std::mem::take(&mut current));
                    continue;
                }
                _ => (),
            }
            current.raw.push(item);
        }
        Err(Failure::at(
            name.loc,
            format!("unterminated invocation of macro '{}'", name.text),
        ))
    }

    fn substitute(
        &mut self,
        def: &Definition,
        mut args: Vec<Argument>,
        call: &Item,
        depth: usize,
        out: &mut Vec<Item>,
    ) -> Result<(), Failure> {
        let loc = call.token.loc;
        if def.body.is_empty() && call.token.text.as_bytes() == b"__attribute__" && args.len() == 1
        {
            // An empty fallback must not erase a change to the ABI.
            // Expand aliases and token pastes before checking the list.
            let mut attributes: Vec<Item> =
                self.rescan(args.pop().unwrap().raw.into_iter(), depth + 1)?;
            attributes.retain(|item| !is_hint(item));
            let attributes: Vec<Token> = attributes.into_iter().map(Token::from).collect();
            if matches!(attributes.as_slice(), [outer, name, open, args @ .., close, end]
                if matches!(name.text.as_ref(), "aligned" | "__aligned__")
                    && outer.kind == TokenKind::LParen && open.kind == TokenKind::LParen
                    && !args.iter().any(|t| t.kind == TokenKind::Comma)
                    && close.kind == TokenKind::RParen && end.kind == TokenKind::RParen)
                || matches!(attributes.as_slice(), [open, name, close]
                    if matches!(name.text.as_ref(), "packed" | "__packed__")
                        && open.kind == TokenKind::LParen && close.kind == TokenKind::RParen)
            {
                // Leave supported layout attributes for the parser, which
                // knows which declaration each one applies to.
                out.push(call.clone());
                let open = Token::new(TokenKind::LParen, "(", false, loc);
                let close = Token::new(TokenKind::RParen, ")", false, loc);
                for token in std::iter::once(open).chain(attributes).chain([close]) {
                    out.push(Item {
                        token,
                        hidden: call.hidden.clone(),
                    });
                }
            } else if ignorable_attributes(&attributes) {
                if self.notes() {
                    self.hint(Notes::attributes(&attributes), loc, depth, out);
                }
            } else {
                // Keep unsupported attributes for -E. The declaration probe
                // drops the whole system declaration, while the parser
                // diagnoses the same token in user code.
                let text = format!("__attribute__({})", super::spell(&attributes));
                self.charge(loc, text.len())?;
                out.push(Item {
                    token: Token::new(TokenKind::KwOther, text, false, loc),
                    hidden: call.hidden.clone(),
                });
            }
            return Ok(());
        }
        if def.body.is_empty() && self.notes() {
            self.hint(Notes::empty_macro(&call.token.text), loc, depth, out);
        }
        let start = out.len();
        let mut parts = def.body.iter().peekable();
        let mut group = start;
        let mut space = false;
        while let Some(part) = parts.next() {
            // An empty operand of ## is a placemarker, not permission to
            // paste some earlier, unrelated token. Keep the chain's start.
            let paste = is_paste(&part.text);
            let part = if paste {
                parts.next().unwrap()
            } else {
                group = out.len();
                space |= part.space;
                part
            };
            let mid = out.len();
            if def.parameters.is_some() && is_hash(&part.text) {
                let index = parts.next().unwrap().parameter.unwrap();
                let value = stringify(&self.plain(&args[index].raw));
                self.charge(loc, value.len())?;
                out.push(Item {
                    token: Token::new(TokenKind::StringLiteral, value, space, loc),
                    hidden: call.hidden.clone(),
                });
            } else if let Some(index) = part.parameter {
                // GNU ", ## pack" distinguishes a missing argument from
                // an explicitly empty one and never pastes a nonempty pack.
                if paste
                    && mid == group + 1
                    && out[group].token.kind == TokenKind::Comma
                    && index + 1 == args.len()
                    && def.parameters.as_ref().is_some_and(|p| p.variadic)
                {
                    if args[index].omitted {
                        out.pop();
                        continue;
                    }
                    group = mid;
                }
                let arg = &mut args[index];
                let plain;
                let value = if paste || parts.peek().is_some_and(|next| is_paste(&next.text)) {
                    plain = self.plain(&arg.raw);
                    plain.as_ref()
                } else if arg.expanded.is_none()
                    && !arg.raw.iter().any(|t| self.macros.expandable(&t.token))
                {
                    arg.raw.as_slice()
                } else {
                    // Prescan lazily: unused, stringified and pasted arguments
                    // need not even contain well-formed macro invocations.
                    if arg.expanded.is_none() {
                        arg.expanded = Some(self.rescan(arg.raw.iter().cloned(), depth + 1)?);
                    }
                    arg.expanded.as_ref().unwrap()
                };
                for item in value {
                    self.charge(loc, size_of::<Item>() + item.token.text.as_bytes().len())?;
                    out.push(item.clone());
                }
            } else {
                self.charge(loc, part.text.as_bytes().len())?;
                out.push(Item {
                    token: Token::new(part.kind, part.text.clone(), space, loc),
                    hidden: call.hidden.clone(),
                });
            }
            if out.len() > mid {
                if mid == group {
                    self.trim(&mut out[mid..]);
                    out[mid].token.space = space;
                } else {
                    let right = out.remove(mid);
                    self.paste(&mut out[mid - 1], right, loc)?;
                }
                space = false;
            }
        }
        for item in &mut out[start..] {
            if Rc::ptr_eq(&item.hidden, &call.hidden) {
                continue;
            }
            if item.hidden.iter().all(|key| call.hidden.contains(key)) {
                item.hidden = call.hidden.clone();
            } else if !call.hidden.iter().all(|key| item.hidden.contains(key)) {
                self.charge(
                    loc,
                    size_of::<Item>() * (item.hidden.len() + call.hidden.len()),
                )?;
                let hidden = Rc::make_mut(&mut item.hidden);
                for key in call.hidden.iter() {
                    if !hidden.contains(key) {
                        hidden.push(*key);
                    }
                }
            }
        }
        Ok(())
    }

    fn paste(&mut self, left: &mut Item, right: Item, loc: Loc) -> Result<(), Failure> {
        let a = &left.token.text;
        let b = &right.token.text;
        self.charge(loc, a.len() + b.len())?;
        let joined = format!("{a}{b}");
        let mut tokens = tokenize(&joined, loc)?;
        if tokens.len() != 1 || tokens[0].text.as_ref() != joined {
            return Err(Failure::at(
                loc,
                format!("pasting '{a}' and '{b}' does not form a preprocessing token"),
            ));
        }
        let mut token = tokens.pop().unwrap();
        token.space = left.token.space;
        left.token = token;
        if !Rc::ptr_eq(&left.hidden, &right.hidden) {
            Rc::make_mut(&mut left.hidden).intersect(&right.hidden);
        }
        Ok(())
    }
}

fn is_hint(item: &Item) -> bool {
    item.token.text.as_bytes() == HINT.as_bytes()
}

fn ignorable_attributes(tokens: &[Token]) -> bool {
    let [open, list @ .., close] = tokens else {
        return false;
    };
    if open.kind != TokenKind::LParen || close.kind != TokenKind::RParen {
        return false;
    }
    // Only ignore known hints. Commas in e.g. format(printf, 1, 2)
    // belong to the arguments of a single attribute.
    let mut need_name = true;
    let mut nesting = 0;
    for (i, token) in list.iter().enumerate() {
        match token.kind {
            TokenKind::LParen if !need_name => nesting += 1,
            TokenKind::RParen if nesting > 0 => nesting -= 1,
            _ if nesting > 0 => {}
            TokenKind::Comma => need_name = true,
            // Every symbol already has the default visibility.
            TokenKind::Ident
                if need_name
                    && matches!(token.text.as_ref(), "visibility" | "__visibility__")
                    && list
                        .get(i + 2)
                        .is_some_and(|t| t.text.as_ref() == "\"default\"") =>
            {
                need_name = false;
            }
            // Thread-local objects always use the initial-exec model.
            TokenKind::Ident
                if need_name
                    && matches!(token.text.as_ref(), "tls_model" | "__tls_model__")
                    && list
                        .get(i + 2)
                        .is_some_and(|t| t.text.as_ref() == "\"initial-exec\"") =>
            {
                need_name = false;
            }
            TokenKind::Ident if need_name && attribute_hint(&token.text) => need_name = false,
            _ => return false,
        }
    }
    nesting == 0
}

fn attribute_hint(name: &str) -> bool {
    let name = name
        .strip_prefix("__")
        .and_then(|s| s.strip_suffix("__"))
        .unwrap_or(name);
    matches!(
        name,
        "unused"
            | "deprecated"
            | "format"
            | "format_arg"
            | "alloc_size"
            | "malloc"
            | "noreturn"
            | "sentinel"
            | "warn_unused_result"
            | "always_inline"
            | "noinline"
            | "nonnull"
            | "nothrow"
            | "pure"
            | "const"
            | "hot"
            | "cold"
            | "leaf"
            | "noclone"
            | "flatten"
            | "artificial"
            | "returns_nonnull"
            | "assume_aligned"
            | "alloc_align"
            | "fallthrough"
            | "nonstring"
            | "access"
            // kqcc performs no type-based alias analysis.
            | "may_alias"
            | "no_sanitize"
            | "no_sanitize_address"
            | "no_sanitize_memory"
            | "no_sanitize_thread"
            | "no_sanitize_undefined"
    )
}

fn stringify(raw: &[Item]) -> String {
    let mut s = String::from("\"");
    for (i, item) in raw.iter().enumerate() {
        if i != 0 && item.token.space {
            s.push(' ');
        }
        let text = &item.token.text;
        if text.contains(['\'', '"']) {
            escape(&mut s, text);
        } else {
            s.push_str(text);
        }
    }
    s.push('"');
    s
}

fn quoted(text: &str) -> String {
    let mut s = String::from("\"");
    escape(&mut s, text);
    s.push('"');
    s
}

fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
}
