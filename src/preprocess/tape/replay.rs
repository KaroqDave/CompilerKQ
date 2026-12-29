//! Reuse a completed, single-page user header in this compiler invocation.
//! The tape owns the plan, so another resolved path or another build cannot
//! accidentally select it. Unsupported directives (including nested includes
//! and warnings) make the entire header ineligible.
use super::{Contents, Page, Tape};
use crate::preprocess::macros::{Macros, SavedMacro};
use crate::preprocess::{Output, Spelling, TokenKind};
use crate::stats::Metric;
use crate::types::Ty;

pub(super) struct Replay {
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
        file: u32,
        macros: &mut Macros,
        out: &mut Output,
    ) -> bool {
        let Self::Shared(header) = self else {
            return false;
        };
        let Some(Some(plan)) = header.replay.get() else {
            return false;
        };
        let valid = Metric::ReplayCheck.time(|| {
            (out.position() as usize + plan.output.bytes.len() + 2 < u32::MAX as usize)
                && plan.absent.iter().all(|word| !macros.defined(word))
        });
        if !valid {
            return false;
        }
        // No mutations until every precondition holds. Remap positions to
        // this inclusion, retaining normal tokens for diagnostics, body
        // comparisons, and includes in contexts other than file scope.
        for definition in &plan.definitions {
            macros.restore(definition);
        }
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
        Metric::Replayed.add(1);
        true
    }
}

impl Replay {
    fn capture(page: &Page, macros: &Macros, aliases: &[Ty]) -> Option<Self> {
        if aliases.is_empty() || page.block.is_some() {
            return None;
        }
        let mut output = Output::default();
        let mut absent = Vec::new();
        let mut definitions = Vec::new();
        let mut aliases = aliases.iter();
        for line in &page.lines {
            if line.error.is_some() {
                return None;
            }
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
                definitions.push(macros.save_number(&name.text, &last.text)?);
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
            absent,
            definitions,
            output,
        })
    }
}
