//! Keep complete system declarations that our C parser understands. System
//! headers also contain inline implementations and compiler extensions.
//! Neither those nor this filtering affect the raw output of -E.

use super::{Failure, Output, Token, TokenKind};
use crate::parser::Parser;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Declarations {
    current: Vec<Token>,
    braces: usize,
    function: bool,
    ranges: Vec<Range<usize>>,
}

impl Declarations {
    pub fn feed(
        &mut self,
        tokens: impl Iterator<Item = Token>,
        out: &mut Output,
    ) -> Result<(), Failure> {
        for token in tokens {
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
                        continue;
                    }
                }
                TokenKind::Semi if self.braces == 0 => {
                    self.current.push(token);
                    if self.candidate() {
                        let start = out.tokens.len();
                        out.emit(&self.current, false)?;
                        self.ranges.push(start..out.tokens.len());
                    }
                    self.current.clear();
                    continue;
                }
                TokenKind::Ident
                    if matches!(
                        token.text.as_bytes(),
                        b"__extension__" | b"__restrict" | b"__restrict__"
                    ) =>
                {
                    continue;
                }
                _ => {}
            }
            self.current.push(token);
        }
        Ok(())
    }

    fn candidate(&self) -> bool {
        matches!(
            self.current[0].text.as_ref(),
            "typedef" | "struct" | "union" | "enum" | "extern"
        )
    }

    pub fn filter(self, out: &mut Output) {
        let skip = Parser::unsupported_declarations(&out.bytes, &out.tokens, self.ranges);
        // Keep the spelling offsets stable, compact only the token stream.
        let mut read = 0;
        let mut write = 0;
        for range in skip {
            out.tokens.copy_within(read..range.start, write);
            write += range.start - read;
            read = range.end;
        }
        if read != 0 {
            out.tokens.copy_within(read.., write);
            out.tokens.truncate(write + out.tokens.len() - read);
        }
    }
}
