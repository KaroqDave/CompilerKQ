//! Record what a shared header tests and changes while one translation unit
//! processes it. Another can then apply the same changes at once if every
//! macro the header tested has the same state. Recording stops at the first
//! line that needs more than that, such as an include, a macro expansion or
//! a warning, and the replay resumes there.
use super::{Contents, Mark};
use crate::hash::HashSet;
use crate::lexer::TokenKind;
use crate::preprocess::macros::{Definition, Macros};
use crate::preprocess::{FileInput, Group, Guard, Output, Spelling, Token};
use crate::stats::Metric;
use crate::types::Ty;
use std::sync::Arc;

enum Change {
    Define(Spelling, Arc<Definition>),
    Undef(Spelling),
}

#[derive(Default)]
pub(super) struct Replay {
    // Macros tested before the header changed them. None is undefined.
    conditions: Vec<(Spelling, Option<Arc<Definition>>)>,
    changes: Vec<Change>,
    output: Output,
    once: bool,
    // Where to continue. None is the end of the file.
    resume: Option<(Mark, Vec<Group>)>,
    guard: Guard,
}

#[derive(Default)]
pub(in crate::preprocess) struct Recorder {
    plan: Replay,
    // Names whose state is already a condition or set by this header.
    known: HashSet<Spelling>,
    defining: Option<Spelling>,
    // The state before the line being processed.
    pub mark: Mark,
    pub guard: Guard,
}

impl Recorder {
    fn observe(&mut self, name: &Spelling, macros: &Macros) -> bool {
        if macros.builtin(name) || matches!(name.as_bytes(), b"_Pragma" | b"__has_include") {
            return false;
        }
        if self.known.insert(name.clone()) {
            let state = macros.definition(name).cloned();
            self.plan.conditions.push((name.clone(), state));
        }
        true
    }

    // A condition depends on the macros it names and on the ones their
    // replacements name. Pasting could form a name that is not spelled out.
    fn expression(&mut self, args: &[Token], macros: &Macros) -> bool {
        let mut names = Vec::new();
        let mut operand = false;
        for t in args {
            match t.text.as_bytes() {
                b"defined" => operand = true,
                b"(" => {}
                _ if t.kind == TokenKind::Ident => {
                    if t.text.starts_with("__has_") || !self.observe(&t.text, macros) {
                        return false;
                    }
                    if !std::mem::take(&mut operand) {
                        names.push(t.text.clone());
                    }
                }
                _ => operand = false,
            }
        }
        let mut next = 0;
        while let Some(name) = names.get(next) {
            next += 1;
            let Some(definition) = macros.definition(name) else {
                continue;
            };
            let Some(words) = definition.words().filter(|_| names.len() < 64) else {
                return false;
            };
            for word in words {
                if !names.contains(word) {
                    if !self.observe(word, macros) {
                        return false;
                    }
                    names.push(word.clone());
                }
            }
        }
        true
    }

    // Returns false for a line this recording cannot represent.
    pub fn directive(&mut self, line: &[Token], groups: &[Group], macros: &Macros) -> bool {
        let [_, name, args @ ..] = line else {
            return true;
        };
        let active = groups.last().is_none_or(|g| g.active);
        match name.text.as_ref() {
            "ifdef" | "ifndef" | "undef" if active => {
                let [name] = args else {
                    return false;
                };
                if !self.observe(&name.text, macros) {
                    return false;
                }
                if line[1].text.as_ref() == "undef" {
                    self.plan.changes.push(Change::Undef(name.text.clone()));
                }
                true
            }
            "if" if active => self.expression(args, macros),
            "elif" if groups.last().is_some_and(|g| g.parent && !g.taken) => {
                self.expression(args, macros)
            }
            "if" | "ifdef" | "ifndef" | "elif" | "else" | "endif" => true,
            _ if !active => true,
            // Redefinitions depend on the previous definition.
            "define" => match args.first() {
                Some(t) if !macros.defined(&t.text) => {
                    self.defining = Some(t.text.clone());
                    self.observe(&t.text, macros)
                }
                _ => false,
            },
            "pragma" if matches!(args, [once] if once.text.as_ref() == "once") => {
                self.plan.once = true;
                true
            }
            _ => false,
        }
    }

    pub fn directive_done(&mut self, macros: &Macros) {
        if let Some(name) = self.defining.take() {
            if let Some(definition) = macros.definition(&name) {
                let change = Change::Define(name, definition.clone());
                self.plan.changes.push(change);
            }
        }
    }

    // System declarations go through a filter that depends on the types
    // of each translation unit, so only a user header can record them.
    pub fn tokens(&mut self, line: &[Token], macros: &Macros, system: bool) -> bool {
        !system
            && line.iter().all(|t| {
                t.kind != TokenKind::Ident
                    || (!macros.expandable(t) && self.observe(&t.text, macros))
            })
            && line.iter().all(|t| self.plan.output.emit(t, false).is_ok())
    }

    pub fn finish(mut self, contents: &Contents, resume: Option<&[Group]>, aliases: &[Ty]) {
        let Contents::Shared(header) = contents else {
            return;
        };
        let _timer = Metric::ReplayRecord.start();
        self.plan.guard = self.guard;
        self.plan.resume = resume.map(|groups| (self.mark, groups.to_vec()));
        // The parser can skip a declaration if every one it consumed so
        // far has the form it recognises. Only primitive types have the
        // same ID in each translation unit.
        let output = &mut self.plan.output;
        let simple = output.tokens.chunks(4).zip(aliases).all(|(tokens, &ty)| {
            let [typedef, base, name, end] = tokens else {
                return false;
            };
            let expected = match base.kind {
                TokenKind::KwInt => Ty::INT,
                TokenKind::KwLong => Ty::LONG,
                TokenKind::KwChar => Ty::CHAR,
                TokenKind::KwFloat => Ty::FLOAT,
                TokenKind::KwDouble => Ty::DOUBLE,
                _ => return false,
            };
            ty == expected
                && typedef.kind == TokenKind::KwTypedef
                && name.kind == TokenKind::Ident
                && end.kind == TokenKind::Semi
        });
        if simple && output.tokens.len() == 4 * aliases.len() {
            output.aliases = aliases.to_vec();
        }
        let plan = self.plan;
        let useful = plan.once || !plan.changes.is_empty() || !plan.output.tokens.is_empty();
        let _ = header.replay.set(useful.then_some(plan));
    }
}

impl Contents {
    pub(in crate::preprocess) fn recorder(&self) -> Option<Box<Recorder>> {
        matches!(self, Self::Shared(header) if header.replay.get().is_none()).then(Box::default)
    }

    // Report whether the header contained #pragma once.
    pub(in crate::preprocess) fn replay(
        &self,
        input: &mut FileInput,
        macros: &mut Macros,
        out: &mut Output,
        system: bool,
    ) -> bool {
        let Self::Shared(header) = self else {
            return false;
        };
        let Some(Some(plan)) = header.replay.get() else {
            return false;
        };
        let valid = Metric::ReplayCheck.time(|| {
            (plan.output.tokens.is_empty() || (!system && out.tokens.is_empty()))
                && (out.position() as usize + plan.output.bytes.len() + 2 < u32::MAX as usize)
                && plan
                    .conditions
                    .iter()
                    .all(|(name, state)| macros.matches(name, state.as_ref()))
        });
        if !valid {
            return false;
        }
        // No mutations until every precondition holds. Remap positions to
        // this inclusion, retaining normal tokens for diagnostics, body
        // comparisons, and includes in contexts other than file scope.
        for change in &plan.changes {
            match change {
                Change::Define(name, definition) => macros.restore(name, definition),
                Change::Undef(name) => macros.undef(name),
            }
        }
        let file = input.file;
        Metric::Replayed.add(1);
        input.guard = plan.guard.clone();
        if let Some((mark, groups)) = &plan.resume {
            input.lines.resume(mark);
            input.groups.extend(groups.iter().map(|group| {
                let mut group = group.clone();
                group.loc.file = file;
                group
            }));
        } else {
            // Keep the frame until the parser has consumed its tokens. The
            // normal end-of-file path registers its guard and pops the frame.
            input.boundary = true;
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
        plan.once
    }
}
