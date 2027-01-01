//! Report warnings about expanded tokens at their source positions.

use super::{Loc, Macros, Preprocessor, Spelling, Token, TokenKind};
use crate::hash::HashMap;
use crate::warnings::Flag;

/// What macro expansion does to tokens that a warning may depend on. Only
/// kept while a warning is enabled.
#[derive(Default)]
pub(super) struct Notes {
    // Invocations by position, and whether one of them called a function-like
    // macro of a system header.
    calls: HashMap<Loc, bool>,
    // Attributes that expanded to nothing, and the offset of the next token.
    hints: Vec<(u32, Hint)>,
    // What the hint tokens in macro arguments stand for, each once.
    known: Vec<Hint>,
}

/// The text of a token that stands for an attribute in a macro argument
/// until its offset is known. No name has a space. The file number of such a
/// token is its index in `known`.
pub(super) const HINT: &str = "__hint ";

/// An attribute that matters for warnings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    Unused,
    Noreturn,
    Format(Format),
}

/// Argument numbers start at 1. `first` is 0 if the function takes a va_list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub scanf: bool,
    pub string: u32,
    pub first: u32,
}

impl Notes {
    pub fn call(&mut self, loc: Loc, system: bool) {
        *self.calls.entry(loc).or_default() |= system;
    }

    /// Projects define names such as NORETURN as nothing for compilers
    /// other than gcc. The name still says what the author meant.
    pub fn empty_macro(name: &Spelling) -> Vec<Hint> {
        let name = name.to_ascii_lowercase();
        if name.contains("unused") {
            vec![Hint::Unused]
        } else if name.contains("noreturn") {
            vec![Hint::Noreturn]
        } else {
            Vec::new()
        }
    }

    /// The tokens between the outer parentheses of `__attribute__`.
    pub fn attributes(tokens: &[Token]) -> Vec<Hint> {
        let mut hints = Vec::new();
        for (i, token) in tokens.iter().enumerate() {
            match token.text.trim_matches('_') {
                "unused" => hints.push(Hint::Unused),
                "noreturn" => hints.push(Hint::Noreturn),
                "format" => {
                    let args = tokens.get(i + 1..).unwrap_or_default();
                    if let Some(format) = format(args) {
                        hints.push(Hint::Format(format));
                    }
                }
                _ => {}
            }
        }
        hints
    }
}

fn format(tokens: &[Token]) -> Option<Format> {
    let [_, kind, _, string, _, first, ..] = tokens else {
        return None;
    };
    let scanf = match kind.text.trim_matches('_') {
        "printf" | "gnu_printf" => false,
        "scanf" | "gnu_scanf" => true,
        _ => return None,
    };
    if string.kind != TokenKind::Number || first.kind != TokenKind::Number {
        return None;
    }
    Some(Format {
        scanf,
        string: string.text.parse().ok().filter(|&n| n > 0)?,
        first: first.text.parse().ok()?,
    })
}

impl Macros {
    pub(super) fn take_notes(&mut self) {
        self.notes = Some(Default::default());
    }

    pub(super) fn hint_token(&self, hint: Hint, loc: Loc) -> Token {
        let mut file = 0;
        if let Some(notes) = &self.notes {
            let known = &mut notes.borrow_mut().known;
            file = known
                .iter()
                .position(|old| *old == hint)
                .unwrap_or_else(|| {
                    known.push(hint);
                    known.len() - 1
                });
        }
        let file = file as u32;
        Token::new(TokenKind::Ident, HINT, false, Loc { file, ..loc })
    }

    /// Notes what a hint token stands for, before the token at `at`.
    #[cold]
    pub(super) fn record(&self, token: &Token, at: u32) {
        if let Some(notes) = &self.notes {
            let notes = &mut *notes.borrow_mut();
            notes.hints.push((at, notes.known[token.loc.file as usize]));
        }
    }
}

impl Preprocessor<'_> {
    pub(super) fn checks(&self) -> bool {
        self.settings.parser()
    }

    /// The attributes between two offsets in the token stream.
    pub(super) fn hints(&self, start: u32, end: u32) -> Vec<(u32, Hint)> {
        let Some(notes) = &self.macros.notes else {
            return Vec::new();
        };
        let notes = notes.borrow();
        let first = notes.hints.partition_point(|&(at, _)| at < start);
        notes.hints[first..]
            .iter()
            .take_while(|&&(at, _)| at <= end)
            .copied()
            .collect()
    }

    pub(super) fn in_system_header(&self, pos: u32) -> bool {
        self.locate(pos)
            .is_some_and(|loc| self.files[loc.file as usize].system)
    }

    pub(super) fn in_main_file(&self, pos: u32) -> bool {
        self.locate(pos).is_some_and(|loc| loc.file == 0)
    }

    /// A warning that also appears without options, without an excerpt.
    pub(super) fn note(&mut self, flag: Flag, place: &str, msg: &str) {
        if !self.settings.enabled(flag) {
            return;
        }
        let (error, suffix) = self.settings.label(flag);
        self.failed |= error;
        self.warnings.push(if error {
            format!("{place}: error: {msg}{suffix}")
        } else {
            format!("{place}: warning: {msg}")
        });
    }

    pub(super) fn warn(
        &mut self,
        flag: Flag,
        pos: u32,
        until: Option<u32>,
        msg: &str,
        chunks: &[(u32, &[u8])],
    ) {
        if !self.settings.enabled(flag) {
            return;
        }
        let Some(loc) = self.locate(pos) else {
            return;
        };
        // The user cannot change system headers or their macros.
        let system = |notes: &std::cell::RefCell<Notes>| {
            notes.borrow().calls.get(&loc).copied().unwrap_or(false)
        };
        if self.files[loc.file as usize].system || self.macros.notes.as_ref().is_some_and(system) {
            return;
        }
        let (error, suffix) = self.settings.label(flag);
        self.failed |= error;
        let kind = if error { "error" } else { "warning" };
        let text = self.report(pos, until, kind, &format!("{msg}{suffix}"), chunks);
        self.warnings.extend(text.map(|t| t.trim_end().to_owned()));
    }
}
