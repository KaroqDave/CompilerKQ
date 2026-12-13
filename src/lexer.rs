//! Turns source bytes into tokens, on demand.
//!
//! Tokens carry no text of their own, only a position and length in the
//! source, so lexing allocates nothing.

use crate::diag::Error;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TokenKind {
    Ident,
    /// An integer constant, not yet converted to a value.
    Int,
    KwInt,
    KwReturn,
    KwVoid,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Semi,
    Eof,
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub start: u32,
    pub len: u32,
}

pub struct Lexer<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> Lexer<'a> {
    /// `src` must be shorter than 4 GiB so that positions fit in a `u32`.
    pub fn new(src: &'a [u8]) -> Self {
        assert!(src.len() < u32::MAX as usize);
        Lexer { src, pos: 0 }
    }

    pub fn next_token(&mut self) -> Result<Token, Error> {
        self.skip_trivia()?;
        let start = self.pos;
        let Some(&c) = self.src.get(start) else {
            return Ok(self.token(TokenKind::Eof, start));
        };

        let kind = match c {
            b'(' => self.punct(TokenKind::LParen),
            b')' => self.punct(TokenKind::RParen),
            b'{' => self.punct(TokenKind::LBrace),
            b'}' => self.punct(TokenKind::RBrace),
            b';' => self.punct(TokenKind::Semi),
            b'0'..=b'9' => {
                self.skip_word();
                TokenKind::Int
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                self.skip_word();
                match &self.src[start..self.pos] {
                    b"int" => TokenKind::KwInt,
                    b"return" => TokenKind::KwReturn,
                    b"void" => TokenKind::KwVoid,
                    _ => TokenKind::Ident,
                }
            }
            b'#' => {
                return Err(Error::at(
                    start as u32,
                    "preprocessor directives are not supported yet",
                ));
            }
            _ => {
                let shown = if c.is_ascii_graphic() {
                    format!("'{}'", c as char)
                } else {
                    format!("byte 0x{c:02X}")
                };
                return Err(Error::at(start as u32, format!("unexpected {shown}")));
            }
        };
        Ok(self.token(kind, start))
    }

    fn token(&self, kind: TokenKind, start: usize) -> Token {
        Token {
            kind,
            start: start as u32,
            len: (self.pos - start) as u32,
        }
    }

    fn punct(&mut self, kind: TokenKind) -> TokenKind {
        self.pos += 1;
        kind
    }

    /// Advances over letters, digits and underscores.
    fn skip_word(&mut self) {
        while let Some(&c) = self.src.get(self.pos) {
            if !(c.is_ascii_alphanumeric() || c == b'_') {
                break;
            }
            self.pos += 1;
        }
    }

    /// Skips whitespace and comments.
    fn skip_trivia(&mut self) -> Result<(), Error> {
        loop {
            match self.src.get(self.pos) {
                Some(b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C) => self.pos += 1,
                Some(b'/') => match self.src.get(self.pos + 1) {
                    Some(b'/') => {
                        let rest = &self.src[self.pos..];
                        self.pos += rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
                    }
                    Some(b'*') => {
                        let body = &self.src[self.pos + 2..];
                        let Some(end) = body.windows(2).position(|w| w == b"*/") else {
                            return Err(Error::at(self.pos as u32, "unterminated comment"));
                        };
                        self.pos += 2 + end + 2;
                    }
                    _ => return Ok(()),
                },
                _ => return Ok(()),
            }
        }
    }
}
