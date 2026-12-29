//! Keep complete system declarations that our C parser understands. System
//! headers also contain inline implementations and compiler extensions.
//! Neither those nor this filtering affect the raw output of -E.

use super::{Failure, Output, Token, TokenKind, is_ident, quoted_string};
use crate::lexer;
use crate::parser::HeaderTypes;
use crate::stats::Metric;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Declarations {
    current: Vec<Token>,
    braces: usize,
    function: bool,
    ranges: Vec<Range<usize>>,
}

impl Declarations {
    pub fn feed(&mut self, token: Token, out: &mut Output) -> Result<(), Failure> {
        match token.kind {
            TokenKind::LBrace => {
                if self.braces == 0 {
                    self.function = self
                        .current
                        .last()
                        .is_some_and(|t| t.kind == TokenKind::RParen);
                }
                self.braces += 1;
            }
            TokenKind::RBrace => {
                self.braces = self.braces.saturating_sub(1);
                if self.braces == 0 && self.function {
                    self.current.clear();
                    return Ok(());
                }
            }
            TokenKind::Semi if self.braces == 0 => {
                self.redirect();
                self.current.push(token);
                let _timer = Metric::Filter.start();
                if self.candidate() {
                    let start = out.tokens.len();
                    for t in &self.current {
                        out.emit(t, false)?;
                    }
                    self.ranges.push(start..out.tokens.len());
                }
                self.current.clear();
                return Ok(());
            }
            TokenKind::Ident
                if matches!(
                    token.text.as_bytes(),
                    b"__extension__" | b"__restrict" | b"__restrict__"
                ) =>
            {
                return Ok(());
            }
            _ => {}
        }
        self.current.push(token);
        Ok(())
    }

    // Only import the simple __asm__ ("symbol") suffix from __REDIRECT.
    // Leave other assembly extensions for the declaration probe to reject.
    fn redirect(&mut self) {
        let [.., asm, open, label, close] = self.current.as_slice() else {
            return;
        };
        if asm.text.as_bytes() != b"__asm__"
            || open.kind != TokenKind::LParen
            || close.kind != TokenKind::RParen
        {
            return;
        }
        let Some(symbol) = quoted_string(&label.text).filter(|s| is_ident(s)) else {
            return;
        };
        let redirect = Token::new(TokenKind::Redirect, symbol, label.space, label.loc);
        self.current.truncate(self.current.len() - 4);
        self.current.push(redirect);
    }

    fn candidate(&self) -> bool {
        // glibc declares alloca but provides no callable function. It
        // requires a compiler builtin that allocates in the caller's frame.
        if matches!(self.current.as_slice(), [storage, result, star, name, open, ..]
            if name.text.as_ref() == "alloca" && open.kind == TokenKind::LParen
                && storage.text.as_ref() == "extern" && result.text.as_ref() == "void"
                && star.kind == TokenKind::Star)
        {
            return false;
        }
        // Most installed declarations begin with one of these words.
        // They still need the type probe, but no scan for a parameter list.
        match self.current[0].text.as_bytes() {
            b"typedef" | b"struct" | b"union" | b"enum" | b"extern" => return true,
            b"static" => return false,
            _ => {}
        }
        // Some libraries omit extern on prototypes. glibc also provides
        // initialized name tables when SYSLOG_NAMES is defined.
        self.current
            .windows(2)
            .any(|pair| pair[0].kind == TokenKind::Ident && pair[1].kind == TokenKind::LParen)
            || matches!(self.current.as_slice(), [_, name, open, ..] if name.kind==TokenKind::Ident && open.kind==TokenKind::LBracket)
                && self.current.iter().any(|t| t.kind == TokenKind::Assign)
    }

    pub fn filter<'a>(
        &mut self,
        types: &mut HeaderTypes<'a>,
        src: &'a [u8],
        base: u32,
        tokens: &mut Vec<lexer::Token>,
    ) {
        if self.ranges.is_empty() {
            return;
        }
        let _timer = Metric::Filter.start();
        // Keep spelling offsets stable as we remove rejected declarations.
        let mut read = 0;
        let mut write = 0;
        for range in self.ranges.drain(..) {
            if types.accepts(src, base, &tokens[range.clone()]) {
                continue;
            }
            tokens.copy_within(read..range.start, write);
            write += range.start - read;
            read = range.end;
        }
        if read != 0 {
            tokens.copy_within(read.., write);
            tokens.truncate(write + tokens.len() - read);
        }
    }
}
