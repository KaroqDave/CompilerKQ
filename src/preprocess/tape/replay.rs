//! Replay a single-page user header after resolving its path. For a guarded
//! wrapper, replay only the opening guard and resume at the first include.
//! This leaves nested searches, diagnostics and macro effects in order.
use super::{Contents, Page, Tape};
use crate::preprocess::macros::{Macros, SavedMacro};
use crate::preprocess::{FileInput, Group, Guard, Output, Spelling, TokenKind};
use crate::stats::Metric;
use crate::types::Ty;

pub(super) struct Replay {
    guard: Option<Spelling>,
    nested: Option<crate::diag::Loc>,
    absent: Vec<Spelling>,
    definitions: Vec<SavedMacro>,
    output: Output,
}

impl Contents {
    pub(in crate::preprocess) fn record(&self, macros: &Macros, aliases: &[Ty]) {
        let Self::Shared(header) = self else {
            return;
        };
        let Tape::Pages { pages, .. } = &header.tape else {
            return;
        };
        let [page] = pages.as_slice() else {
            return;
        };
        let Some(page) = page.get() else {
            return;
        };
        header
            .replay
            .get_or_init(|| Metric::ReplayRecord.time(|| Replay::capture(page, macros, aliases)));
    }

    pub(in crate::preprocess) fn replay(
        &self,
        input: &mut FileInput,
        macros: &mut Macros,
        out: &mut Output,
    ) {
        let Self::Shared(header) = self else {
            return;
        };
        let Some(Some(plan)) = header.replay.get() else {
            return;
        };
        let valid = Metric::ReplayCheck.time(|| {
            (out.position() as usize + plan.output.bytes.len() + 2 < u32::MAX as usize)
                && plan.absent.iter().all(|word| !macros.defined(word))
        });
        if !valid {
            return;
        }
        // No mutations until every precondition holds. Remap positions to
        // this inclusion, retaining normal tokens for diagnostics, body
        // comparisons, and includes in contexts other than file scope.
        for definition in &plan.definitions {
            macros.restore(definition);
        }
        let file = input.file;
        Metric::Replayed.add(1);
        if let Some(name) = &plan.guard {
            if let Some(mut loc) = plan.nested {
                loc.file = file;
                input.lines.index = 2;
                input.groups.push(Group {
                    parent: true,
                    active: true,
                    taken: true,
                    seen_else: false,
                    loc,
                });
                input.guard = Guard::Defined(name.to_string());
                return;
            }
            input.guard = Guard::Closed(name.to_string());
        }
        // Keep the frame until the parser has consumed its tokens. The
        // normal end-of-file path registers its guard and pops the frame.
        input.boundary = true;
        let start = out.position();
        out.bytes.extend_from_slice(&plan.output.bytes);
        out.aliases.extend_from_slice(&plan.output.aliases);
        out.tokens
            .extend(plan.output.tokens.iter().map(|&mut_token| {
                let mut token = mut_token;
                token.start += start;
                token
            }));
        out.locations
            .extend(plan.output.locations.iter().map(|&(pos, mut loc)| {
                loc.file = file;
                (pos + start, loc)
            }));
    }
}

fn opening_guard(page: &Page, macros: &Macros) -> Option<(Spelling, SavedMacro)> {
    let [first, second, _, .., last] = &*page.lines else {
        return None;
    };
    let [hash, directive, name] = &page.tokens[first.tokens.clone()] else {
        return None;
    };
    let [mark, define, word, body @ ..] = &page.tokens[second.tokens.clone()] else {
        return None;
    };
    let [end, endif] = &page.tokens[last.tokens.clone()] else {
        return None;
    };
    if hash.text.as_bytes() != b"#"
        || directive.text.as_bytes() != b"ifndef"
        || mark.text.as_bytes() != b"#"
        || define.text.as_bytes() != b"define"
        || word.text != name.text
        || name.kind != TokenKind::Ident
        || name.text.as_bytes().starts_with(b"__")
        || matches!(name.text.as_bytes(), b"defined" | b"_Pragma")
        || end.text.as_bytes() != b"#"
        || endif.text.as_bytes() != b"endif"
    {
        return None;
    }
    let value = match body {
        [] => None,
        [t] if t.kind == TokenKind::Number && t.space => Some(&t.text),
        _ => return None,
    };
    Some((name.text.clone(), macros.save_literal(&name.text, value)?))
}

impl Replay {
    fn capture(page: &Page, macros: &Macros, aliases: &[Ty]) -> Option<Self> {
        if page.block.is_some() || page.lines.iter().any(|line| line.error.is_some()) {
            return None;
        }
        let mut output = Output::default();
        let mut absent = Vec::new();
        let mut definitions = Vec::new();
        let tokens = |i: usize| &page.tokens[page.lines[i].tokens.clone()];
        let mut lines = &page.lines[..];
        let mut guard = None;
        if let Some((name, definition)) = opening_guard(page, macros) {
            definitions.push(definition);
            absent.push(name.clone());
            guard = Some(name);
            lines = &lines[2..lines.len() - 1];
            if matches!(tokens(2), [hash, include, ..] if hash.text.as_bytes() == b"#" && include.text.as_bytes() == b"include")
            {
                return Some(Self {
                    guard,
                    nested: Some(tokens(0)[0].loc),
                    absent,
                    definitions,
                    output,
                });
            }
        }
        if aliases.is_empty() {
            return None;
        }
        let mut aliases = aliases.iter();
        for line in lines {
            let tokens = &page.tokens[line.tokens.clone()];
            let [first, second, name, last] = tokens else {
                return None;
            };
            if name.kind != TokenKind::Ident
                || name.text.as_bytes().starts_with(b"__")
                || name.text.as_bytes() == b"_Pragma"
            {
                return None;
            }
            if first.text.as_bytes() == b"#"
                && second.text.as_bytes() == b"define"
                && last.kind == TokenKind::Number
            {
                definitions.push(macros.save_literal(&name.text, Some(&last.text))?);
                absent.push(name.text.clone());
                continue;
            }
            if first.text.as_bytes() != b"typedef" || last.kind != TokenKind::Semi {
                return None;
            }
            // Only primitive types have stable IDs across translation units.
            // Check the actual type recorded by the first parser against
            // the unexpanded tape before sharing the declaration.
            let ty = *aliases.next()?;
            let expected = match second.text.as_bytes() {
                b"int" => Ty::INT,
                b"long" => Ty::LONG,
                b"char" => Ty::CHAR,
                b"float" => Ty::FLOAT,
                b"double" => Ty::DOUBLE,
                _ => return None,
            };
            if ty != expected || crate::lexer::word_kind(name.text.as_bytes()) != TokenKind::Ident {
                return None;
            }
            for token in tokens {
                if token.kind == TokenKind::Ident {
                    if macros.defined(&token.text) {
                        return None;
                    }
                    absent.push(token.text.clone());
                }
                output.emit(token, false).ok()?;
            }
            output.aliases.push(ty);
        }
        if aliases.next().is_some() {
            return None;
        }
        Some(Self {
            guard,
            nested: None,
            absent,
            definitions,
            output,
        })
    }
}
