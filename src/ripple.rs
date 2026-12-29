//! Optional, per-input observations. A changed spelling is a candidate
//! dependency, never evidence that reusing code is safe.
use crate::cache::checksum;
use crate::diag::Loc;
use crate::lexer::{Lexer, Token, TokenKind};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

pub type Trace = Rc<RefCell<Ripple>>;

#[derive(Default)]
struct Declaration {
    start: u32,
    names: Vec<String>,
    body: Option<u32>,
}

struct Word {
    token: Token,
    text: String,
    loc: Option<Loc>,
}

#[derive(Default)]
pub struct Ripple {
    words: Vec<Word>,
    declarations: Vec<Declaration>,
    expansions: HashMap<Loc, Vec<(String, u64)>>,
    parsed: BTreeSet<String>,
    generated: BTreeSet<String>,
}

impl Ripple {
    pub fn source(&mut self, src: &[u8]) {
        let mut lexer = Lexer::new(src);
        while let Ok(token) = lexer.next_token() {
            if token.kind == TokenKind::Eof {
                break;
            }
            self.word(token, lexer.bytes(token), None);
        }
    }

    pub fn word(&mut self, token: Token, text: &[u8], loc: Option<Loc>) {
        self.words.push(Word {
            token,
            text: String::from_utf8_lossy(text).into_owned(),
            loc,
        });
    }

    pub fn expansion(&mut self, loc: Loc, name: &str, value: u64) {
        self.expansions
            .entry(loc)
            .or_default()
            .push((name.to_owned(), value));
    }

    pub fn declaration(&mut self, start: u32) {
        self.declarations.push(Declaration {
            start,
            ..Default::default()
        });
    }

    pub fn name(&mut self, name: &str) {
        self.declarations
            .last_mut()
            .unwrap()
            .names
            .push(name.to_owned());
    }

    pub fn function(&mut self, name: &str, start: u32) {
        self.declarations.last_mut().unwrap().body = Some(start);
        self.parsed.insert(name.to_owned());
    }

    pub fn skipped(&mut self, name: &str) {
        self.parsed.remove(name);
    }

    pub fn generated(&mut self, name: &str) {
        self.generated.insert(name.to_owned());
    }

    // Follow references through aliases and file-scope declarations. Keep
    // tags separate from ordinary identifiers. Local shadowing can give
    // extra edges, so report the actual parser and emitter work separately.
    fn graph(&self) -> Graph {
        let mut graph = Graph::default();
        for (i, decl) in self.declarations.iter().enumerate() {
            let from = self.words.partition_point(|w| w.token.start < decl.start);
            let end = self.declarations.get(i + 1).map_or(u32::MAX, |d| d.start);
            let to = self.words.partition_point(|w| w.token.start < end);
            let words = &self.words[from..to];
            let mut keys = Vec::new();
            let mut uses = BTreeSet::new();
            let mut signature = Vec::new();
            let mut body = Vec::new();
            for (j, word) in words.iter().enumerate() {
                let in_body = decl.body.is_some_and(|p| word.token.start >= p);
                let bytes = if in_body { &mut body } else { &mut signature };
                bytes.push(word.token.kind as u8);
                bytes.extend(word.text.as_bytes());
                bytes.push(0);
                if word.token.kind == TokenKind::Ident {
                    let tag = j > 0
                        && matches!(
                            words[j - 1].token.kind,
                            TokenKind::KwStruct | TokenKind::KwUnion | TokenKind::KwEnum
                        );
                    if tag {
                        let key = format!("layout {}", word.text);
                        if !in_body
                            && words
                                .get(j + 1)
                                .is_some_and(|w| w.token.kind == TokenKind::LBrace)
                        {
                            keys.push(key.clone());
                        }
                        uses.insert(key);
                    } else {
                        uses.insert(format!("declaration {}", word.text));
                    }
                }
                if let Some(macros) = word.loc.and_then(|loc| self.expansions.get(&loc)) {
                    for (name, value) in macros {
                        let key = format!("macro {name}");
                        graph.values.entry(key.clone()).or_default().insert(*value);
                        uses.insert(key);
                    }
                }
            }
            for name in &decl.names {
                keys.push(format!("declaration {name}"));
            }
            for key in &keys {
                graph
                    .values
                    .entry(key.clone())
                    .or_default()
                    .insert(checksum(&signature));
            }
            if decl.body.is_some() {
                let key = format!("body {}", decl.names[0]);
                graph
                    .values
                    .entry(key.clone())
                    .or_default()
                    .insert(checksum(&body));
                keys = vec![key];
            }
            for dep in uses {
                graph
                    .users
                    .entry(dep)
                    .or_default()
                    .extend(keys.iter().cloned());
            }
        }
        graph
    }

    pub fn report(
        &self,
        input: &str,
        path: PathBuf,
        object: &[u8],
        messages: &mut Vec<String>,
    ) -> Option<(PathBuf, Vec<u8>)> {
        let old = fs::read(&path).ok();
        let previous = old.as_deref().and_then(decode);
        let status = match previous {
            None => "new",
            Some((bytes, _)) if bytes == object => "unchanged",
            _ => "changed",
        };
        let list =
            |set: &BTreeSet<String>| set.iter().map(String::as_str).collect::<Vec<_>>().join(",");
        messages.push(format!(
            "ripple: {input} output={status} parsed=[{}] generated=[{}]",
            list(&self.parsed),
            list(&self.generated)
        ));
        if self.words.is_empty() && status == "unchanged" {
            return None;
        }
        let graph = self.graph();
        let mut out = (object.len() as u64).to_le_bytes().to_vec();
        out.extend_from_slice(object);
        let mut records = BTreeSet::new();
        for (key, values) in &graph.values {
            for value in values {
                records.insert(format!("{key} {value:x}"));
            }
        }
        // An initial whole-object restore records bytes without parsing.
        if let Some((_, snapshot)) = previous.filter(|(_, state)| !state.is_empty()) {
            let before = snapshot.lines().map(String::from).collect();
            let mut changed = BTreeSet::new();
            for record in records.symmetric_difference(&before) {
                if let Some((key, _)) = record.rsplit_once(' ') {
                    changed.insert(key);
                }
            }
            for key in changed {
                let functions = graph.affected(key);
                if !functions.is_empty() {
                    messages.push(format!("ripple: {input} {key} -> [{}]", list(&functions)));
                }
            }
        }
        for record in records {
            out.extend(record.as_bytes());
            out.push(b'\n');
        }
        out.extend(checksum(&out).to_le_bytes());
        (old.as_deref() != Some(&out)).then_some((path, out))
    }
}

fn decode(bytes: &[u8]) -> Option<(&[u8], &str)> {
    let (data, sum) = bytes.split_last_chunk()?;
    if checksum(data) != u64::from_le_bytes(*sum) {
        return None;
    }
    let (len, data) = data.split_first_chunk()?;
    let (object, state) = data.split_at_checked(u64::from_le_bytes(*len) as usize)?;
    Some((object, std::str::from_utf8(state).ok()?))
}

#[derive(Default)]
struct Graph {
    values: BTreeMap<String, BTreeSet<u64>>,
    users: HashMap<String, BTreeSet<String>>,
}

impl Graph {
    fn affected(&self, key: &str) -> BTreeSet<String> {
        let mut result = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut work = vec![key];
        while let Some(node) = work.pop() {
            if !seen.insert(node) {
                continue;
            }
            if let Some(function) = node.strip_prefix("body ") {
                result.insert(function.to_owned());
            } else if let Some(users) = self.users.get(node) {
                work.extend(users.iter().map(String::as_str));
            }
        }
        result
    }
}

// Compare complete declarations only. Both snapshots carry the parser's
// boundaries, so a deletion is checked as strictly as an insertion.
#[derive(Default)]
pub struct Edits(Vec<Vec<u8>>);

impl Edits {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn referenced(&self, input: &[u8]) -> bool {
        self.0
            .iter()
            .any(|name| input.windows(name.len()).any(|bytes| bytes == name))
    }

    pub fn compare(&mut self, history: &[u8], old: (&[u8], &[u8]), new: (&[u8], &[u8])) -> bool {
        let (Some(a), Some(b)) = (Ranges::read(old), Ranges::read(new)) else {
            return false;
        };
        if a.kind != b.kind || a.prefix != b.prefix || a.signature != b.signature {
            return false;
        }
        let (mut left, mut right) = (&a.items[..], &b.items[..]);
        let mut retained = vec![a.prefix, a.signature];
        while !left.is_empty() || !right.is_empty() {
            if left.first() == right.first() {
                retained.push(left[0]);
                left = &left[1..];
                right = &right[1..];
                continue;
            }
            // Bound lookahead and name searches on large, unrelated edits.
            if self.0.len() >= 32 {
                return false;
            }
            let item = if let Some((head, tail)) =
                left.split_first().filter(|(h, _)| !right.contains(h))
            {
                left = tail;
                head
            } else if let Some((head, tail)) =
                right.split_first().filter(|(h, _)| !left.contains(h))
            {
                right = tail;
                head
            } else {
                return false;
            };
            let Some(name) = simple_name(a.kind, item) else {
                return false;
            };
            if history.windows(name.len()).any(|bytes| bytes == name) {
                return false;
            }
            self.0.push(name);
        }
        // Any mention in either the retained history or a candidate body
        // is ambiguous (including shadowing). Reparse in that case.
        !retained.iter().any(|bytes| self.referenced(bytes))
    }
}

struct Ranges<'a> {
    kind: u8,
    prefix: &'a [u8],
    items: Vec<&'a [u8]>,
    signature: &'a [u8],
}

impl<'a> Ranges<'a> {
    fn read((mut starts, input): (&[u8], &'a [u8])) -> Option<Self> {
        let (&kind, bytes) = input.split_first()?;
        let (first, rest) = starts.split_first_chunk()?;
        starts = rest;
        let mut start = usize::from_le_bytes(*first);
        let prefix = bytes.get(..start)?;
        let mut items = Vec::new();
        while !starts.is_empty() {
            let (next, rest) = starts.split_first_chunk()?;
            starts = rest;
            let end = usize::from_le_bytes(*next);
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

fn simple_name(kind: u8, input: &[u8]) -> Option<Vec<u8>> {
    use TokenKind::*;
    let mut encoded = Vec::new();
    let mut bytes = input;
    if kind == 0 {
        let mut lexer = Lexer::new(input);
        loop {
            let t = lexer.next_token().ok()?;
            if t.kind == Eof {
                break;
            }
            encoded.push(t.kind as u8);
            if t.kind == Ident {
                encoded.extend(t.len.to_le_bytes());
                encoded.extend(lexer.bytes(t));
            } else if !matches!(
                t.kind,
                KwExtern | KwTypedef | KwInt | KwLong | KwVoid | LParen | RParen | Semi
            ) {
                return None;
            }
        }
        bytes = &encoded;
    }
    let rest = bytes
        .strip_prefix(&[KwExtern as u8])
        .or_else(|| bytes.strip_prefix(&[KwTypedef as u8]))
        .unwrap_or(bytes);
    let (&ty, rest) = rest.split_first()?;
    if ty != KwInt as u8 && ty != KwLong as u8 {
        return None;
    }
    let (len, rest) = rest.strip_prefix(&[Ident as u8])?.split_first_chunk()?;
    let (name, rest) = rest.split_at_checked(u32::from_le_bytes(*len) as usize)?;
    if name.is_empty()
        || (rest != [Semi as u8] && rest != [LParen as u8, KwVoid as u8, RParen as u8, Semi as u8])
    {
        return None;
    }
    Some(name.to_vec())
}
