//! Keep complete system declarations that our C parser understands. System
//! headers also contain inline implementations and compiler extensions.
//! Neither those nor this filtering affect the raw output of -E.

use super::{Failure, Output, Token};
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
    pub fn feed(&mut self, tokens: Vec<Token>, out: &mut Output) -> Result<(), Failure> {
        for token in tokens {
            match token.text.as_ref() {
                "{" => {
                    if self.braces == 0 {
                        self.function = self.current.last().is_some_and(|t| t.text.as_ref() == ")");
                    }
                    self.braces += 1;
                }
                "}" => {
                    self.braces = self.braces.saturating_sub(1);
                    if self.braces == 0 && self.function {
                        self.current.clear();
                        continue;
                    }
                }
                ";" if self.braces == 0 => {
                    self.current.push(token);
                    if self.candidate() {
                        let start = out.bytes.len();
                        out.emit(&self.current)?;
                        self.ranges.push(start..out.bytes.len());
                    }
                    self.current.clear();
                    continue;
                }
                "__extension__" | "__restrict" | "__restrict__" => continue,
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

    pub fn filter(self, src: &mut [u8]) {
        // Preserve the byte offsets in the diagnostic map.
        for range in Parser::unsupported_declarations(src, self.ranges) {
            src[range].fill(b' ');
        }
    }
}
