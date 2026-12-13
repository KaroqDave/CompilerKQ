//! Macro definitions, argument substitution and rescanning (C11 6.10.3).

use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::rc::Rc;

use super::{Builtins, Failure, Loc, Spelling, Token, TokenKind, is_ident, tokenize};
use crate::stats::Metric;

#[derive(Default)]
pub(super) struct Macros {
    definitions: HashMap<Spelling, (usize, Definition)>,
    next_id: usize,
    undefined_builtins: HashSet<String>,
}

#[derive(PartialEq)]
struct Definition {
    parameters: Option<Parameters>,
    body: Vec<Part>,
}

#[derive(Default, PartialEq)]
struct Parameters {
    indices: HashMap<Spelling, usize>,
    variadic: bool,
}

// Keep the spelling and internal whitespace for redefinition checks. Resolve
// parameter references once, rather than looking them up at each invocation.
#[derive(PartialEq)]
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
    pub(super) fn define(&mut self, tokens: &[Token], loc: Loc) -> Result<(), Failure> {
        let Some((name, mut rest)) = tokens.split_first() else {
            return Err(Failure::at(loc, "expected a macro name after '#define'"));
        };
        if name.kind != TokenKind::Ident {
            return Err(Failure::at(
                name.loc,
                format!("expected a macro name, found '{}'", name.text),
            ));
        }
        if matches!(name.text.as_ref(), "defined" | "__VA_ARGS__") {
            return Err(Failure::at(
                name.loc,
                format!("'{}' cannot be used as a macro name", name.text),
            ));
        }
        let parameters = match rest.first() {
            Some(t) if !t.space && t.text.as_ref() == "(" => Some(parse_parameters(&mut rest)?),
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
            if t.text.as_bytes() == b"__VA_ARGS__"
                && !parameters.as_ref().is_some_and(|p| p.variadic)
            {
                return Err(Failure::at(
                    t.loc,
                    "'__VA_ARGS__' requires a variadic macro",
                ));
            }
            body.push(Part {
                kind: t.kind,
                text: t.text.clone(),
                space: i != 0 && t.space,
                parameter: parameters
                    .as_ref()
                    .and_then(|p| p.indices.get(&t.text).copied()),
            });
        }
        let definition = Definition { parameters, body };
        let redefinition =
            || Failure::at(name.loc, format!("redefinition of macro '{}'", name.text));
        if self.builtin(&name.text) {
            return Err(redefinition());
        }
        match self.definitions.entry(name.text.clone()) {
            Entry::Occupied(old) if old.get().1 != definition => return Err(redefinition()),
            Entry::Occupied(_) => {}
            Entry::Vacant(slot) => {
                slot.insert((self.next_id, definition));
                self.next_id += 1;
            }
        }
        Ok(())
    }

    pub(super) fn undef(&mut self, name: &str) {
        self.definitions.remove(name.as_bytes());
        if self.builtin(name) {
            self.undefined_builtins.insert(name.to_owned());
        }
    }

    fn builtin(&self, name: &str) -> bool {
        matches!(name, "__LINE__" | "__FILE__" | "__DATE__" | "__TIME__")
            && !self.undefined_builtins.contains(name)
    }

    pub(super) fn defined(&self, name: &str) -> bool {
        Metric::Lookups.add(1);
        self.builtin(name) || self.definitions.contains_key(name.as_bytes())
    }

    fn expandable(&self, token: &Token) -> bool {
        if token.kind != TokenKind::Ident {
            return false;
        }
        Metric::Lookups.add(1);
        let text = &token.text;
        self.definitions.contains_key(text)
            || (text.as_bytes().starts_with(b"__") && self.builtin(text))
    }

    pub(super) fn expand(
        &self,
        tokens: Vec<Token>,
        builtins: &Builtins<'_>,
    ) -> Result<Vec<Token>, Failure> {
        let _timer = Metric::Expand.start();
        if !tokens.iter().any(|t| self.expandable(t)) {
            return Ok(tokens);
        }
        let empty = Rc::new(HideSet::EMPTY);
        let source = tokens.into_iter().map(|token| Item {
            token,
            hidden: empty.clone(),
        });
        Expansion {
            macros: self,
            builtins,
            remaining: MAX_WORK,
        }
        .rescan(source, 0)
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

impl HideSet {
    const EMPTY: Self = Self::Inline {
        ids: [0; 3],
        len: 0,
    };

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
    raw: Vec<Item>,
    expanded: Option<Vec<Item>>,
}

// Bound both nested argument prescans and the work of one invocation. A
// depth limit alone does not catch short chains of doubling replacements.
const MAX_DEPTH: usize = 256;
const MAX_WORK: usize = 64 << 20;

struct Expansion<'a> {
    macros: &'a Macros,
    builtins: &'a Builtins<'a>,
    remaining: usize,
}

impl Expansion<'_> {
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
        let mut source = source.peekable();
        let mut pending = Vec::new();
        let mut output = Vec::with_capacity(source.size_hint().0);
        let mut space = false;
        while let Some(mut item) = pending.pop().or_else(|| {
            // Only a fresh source token starts a new budget. Replacement
            // tokens and recursive argument prescans share the caller's.
            if depth == 0 {
                self.remaining = MAX_WORK;
            }
            source.next()
        }) {
            item.token.space |= std::mem::take(&mut space);
            let name = &item.token.text;
            if item.token.kind != TokenKind::Ident {
                output.push(item.into());
                continue;
            }
            let loc = item.token.loc;
            Metric::Lookups.add(1);
            if name.as_bytes().starts_with(b"__") && self.macros.builtin(name) {
                Metric::Expansions.add(1);
                let b = self.builtins;
                let value = match name.as_ref() {
                    "__LINE__" => (i64::from(loc.line) + b.line_delta).to_string(),
                    "__FILE__" => quoted(b.file),
                    "__DATE__" => quoted(b.date),
                    "__TIME__" => quoted(b.time),
                    _ => unreachable!(),
                };
                self.charge(loc, value.len())?;
                item.token.kind = if name.as_bytes() == b"__LINE__" {
                    TokenKind::Number
                } else {
                    TokenKind::StringLiteral
                };
                item.token.text = value.into();
                output.push(item.into());
                continue;
            }
            let Some((id, def)) = self.macros.definitions.get(name) else {
                output.push(item.into());
                continue;
            };
            if item.hidden.contains(id)
                || (def.parameters.is_some()
                    && pending
                        .last()
                        .or_else(|| source.peek())
                        .is_none_or(|t| t.token.kind != TokenKind::LParen))
            {
                output.push(item.into());
                continue;
            }
            Metric::Expansions.add(1);
            if depth >= MAX_DEPTH || item.hidden.len() >= MAX_DEPTH {
                return Err(Failure::at(loc, "macro expansion is nested too deeply"));
            }
            self.charge(
                loc,
                size_of::<Item>() * (1 + def.body.len() + item.hidden.len()),
            )?;
            let arguments = if let Some(params) = &def.parameters {
                let mut input = std::iter::from_fn(|| pending.pop().or_else(|| source.next()));
                input.next(); // '('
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
            self.substitute(def, arguments, &item, depth, &mut pending)?;
            let replacement = &mut pending[start..];
            if let Some(first) = replacement.first_mut() {
                first.token.space = item.token.space;
                replacement.reverse();
            } else {
                space = item.token.space;
            }
        }
        Ok(output)
    }

    fn arguments(
        &mut self,
        input: impl Iterator<Item = Item>,
        params: &Parameters,
        name: &Token,
    ) -> Result<(Vec<Argument>, Hidden), Failure> {
        let count = params.indices.len();
        let mut args = Vec::new();
        let mut current = Argument::default();
        let mut nesting = 0;
        for item in input {
            self.charge(
                name.loc,
                size_of::<Item>() + item.token.text.as_bytes().len(),
            )?;
            match item.token.kind {
                TokenKind::LParen => nesting += 1,
                TokenKind::RParen if nesting == 0 => {
                    // F() supplies one empty argument unless F takes none.
                    if count != 0 || !args.is_empty() || !current.raw.is_empty() {
                        args.push(current);
                    }
                    if args.len() != count {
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
                let value = stringify(&args[index].raw);
                self.charge(loc, value.len())?;
                out.push(Item {
                    token: Token::new(TokenKind::StringLiteral, value, space, loc),
                    hidden: call.hidden.clone(),
                });
            } else if let Some(index) = part.parameter {
                let arg = &mut args[index];
                let value = if paste
                    || parts.peek().is_some_and(|next| is_paste(&next.text))
                    || (arg.expanded.is_none()
                        && !arg.raw.iter().any(|t| self.macros.expandable(&t.token)))
                {
                    &arg.raw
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
