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

    KwBreak,
    KwContinue,
    KwDo,
    KwElse,
    KwFor,
    KwIf,
    KwInt,
    KwReturn,
    KwVoid,
    KwWhile,
    /// A C keyword that the parser has no use for yet.
    KwOther,

    LParen,
    RParen,
    LBrace,
    RBrace,
    Semi,
    Comma,
    Question,
    Colon,

    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Bang,
    Shl,
    Shr,
    Lt,
    Le,
    Gt,
    Ge,
    EqEq,
    Ne,
    AmpAmp,
    PipePipe,
    PlusPlus,
    MinusMinus,

    Assign,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    ShlEq,
    ShrEq,
    AmpEq,
    PipeEq,
    CaretEq,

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
            b'0'..=b'9' => {
                self.skip_word();
                TokenKind::Int
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                self.skip_word();
                keyword(&self.src[start..self.pos]).unwrap_or(TokenKind::Ident)
            }
            _ => match self.punctuator(c) {
                Some((kind, len)) => {
                    self.pos += len;
                    kind
                }
                None => return Err(self.unexpected(c)),
            },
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

    /// The punctuator starting with `c` at the current position, and its
    /// length. The longest one wins: `<<=` before `<<` before `<`.
    fn punctuator(&self, c: u8) -> Option<(TokenKind, usize)> {
        use TokenKind::*;
        let next = self.src.get(self.pos + 1).copied();
        let after = self.src.get(self.pos + 2).copied();
        Some(match (c, next) {
            (b'(', _) => (LParen, 1),
            (b')', _) => (RParen, 1),
            (b'{', _) => (LBrace, 1),
            (b'}', _) => (RBrace, 1),
            (b';', _) => (Semi, 1),
            (b',', _) => (Comma, 1),
            (b'?', _) => (Question, 1),
            (b':', _) => (Colon, 1),
            (b'~', _) => (Tilde, 1),
            (b'+', Some(b'+')) => (PlusPlus, 2),
            (b'+', Some(b'=')) => (PlusEq, 2),
            (b'+', _) => (Plus, 1),
            (b'-', Some(b'-')) => (MinusMinus, 2),
            (b'-', Some(b'=')) => (MinusEq, 2),
            (b'-', _) => (Minus, 1),
            (b'*', Some(b'=')) => (StarEq, 2),
            (b'*', _) => (Star, 1),
            (b'/', Some(b'=')) => (SlashEq, 2),
            (b'/', _) => (Slash, 1),
            (b'%', Some(b'=')) => (PercentEq, 2),
            (b'%', _) => (Percent, 1),
            (b'&', Some(b'&')) => (AmpAmp, 2),
            (b'&', Some(b'=')) => (AmpEq, 2),
            (b'&', _) => (Amp, 1),
            (b'|', Some(b'|')) => (PipePipe, 2),
            (b'|', Some(b'=')) => (PipeEq, 2),
            (b'|', _) => (Pipe, 1),
            (b'^', Some(b'=')) => (CaretEq, 2),
            (b'^', _) => (Caret, 1),
            (b'!', Some(b'=')) => (Ne, 2),
            (b'!', _) => (Bang, 1),
            (b'=', Some(b'=')) => (EqEq, 2),
            (b'=', _) => (Assign, 1),
            (b'<', Some(b'<')) if after == Some(b'=') => (ShlEq, 3),
            (b'<', Some(b'<')) => (Shl, 2),
            (b'<', Some(b'=')) => (Le, 2),
            (b'<', _) => (Lt, 1),
            (b'>', Some(b'>')) if after == Some(b'=') => (ShrEq, 3),
            (b'>', Some(b'>')) => (Shr, 2),
            (b'>', Some(b'=')) => (Ge, 2),
            (b'>', _) => (Gt, 1),
            _ => return None,
        })
    }

    fn unexpected(&self, c: u8) -> Error {
        let pos = self.pos as u32;
        match c {
            b'\\' if self.line_splice() => self.splice_error(),
            b'#' => Error::at(pos, "preprocessor directives are not supported yet"),
            b'"' => Error::at(pos, "string literals are not supported yet"),
            b'\'' => Error::at(pos, "character constants are not supported yet"),
            _ if c.is_ascii_graphic() => Error::at(pos, format!("unexpected '{}'", c as char)),
            _ => Error::at(pos, format!("unexpected byte 0x{c:02X}")),
        }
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

    fn line_splice(&self) -> bool {
        matches!(self.src.get(self.pos + 1), Some(b'\n' | b'\r'))
    }

    fn splice_error(&self) -> Error {
        Error::at(self.pos as u32, "line splicing is not supported yet")
    }

    // C splices physical lines before recognizing either kind of comment.
    // Ignoring a splice here could turn commented-out code into a statement.
    fn skip_comment(&mut self, line: bool) -> Result<(), Error> {
        let start = self.pos;
        self.pos += 2;
        while let Some(&c) = self.src.get(self.pos) {
            match c {
                b'\\' if self.line_splice() => return Err(self.splice_error()),
                b'\n' | b'\r' if line => return Ok(()),
                b'*' if !line && self.src.get(self.pos + 1) == Some(&b'/') => {
                    self.pos += 2;
                    return Ok(());
                }
                _ => self.pos += 1,
            }
        }
        if line {
            Ok(())
        } else {
            Err(Error::at(start as u32, "unterminated comment"))
        }
    }

    /// Skips whitespace and comments.
    fn skip_trivia(&mut self) -> Result<(), Error> {
        loop {
            match self.src.get(self.pos) {
                Some(b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C) => self.pos += 1,
                Some(b'/') => match self.src.get(self.pos + 1) {
                    Some(b'/') => self.skip_comment(true)?,
                    Some(b'*') => self.skip_comment(false)?,
                    _ => return Ok(()),
                },
                _ => return Ok(()),
            }
        }
    }
}

fn keyword(word: &[u8]) -> Option<TokenKind> {
    use TokenKind::*;
    Some(match word {
        b"break" => KwBreak,
        b"continue" => KwContinue,
        b"do" => KwDo,
        b"else" => KwElse,
        b"for" => KwFor,
        b"if" => KwIf,
        b"int" => KwInt,
        b"return" => KwReturn,
        b"void" => KwVoid,
        b"while" => KwWhile,
        // The rest of the C11 keywords. They are tokens of their own so that
        // `char c;` is reported as unsupported, not as an unknown name.
        b"auto" | b"case" | b"char" | b"const" | b"default" | b"double" | b"enum" | b"extern"
        | b"float" | b"goto" | b"inline" | b"long" | b"register" | b"restrict" | b"short"
        | b"signed" | b"sizeof" | b"static" | b"struct" | b"switch" | b"typedef" | b"union"
        | b"unsigned" | b"volatile" | b"_Alignas" | b"_Alignof" | b"_Atomic" | b"_Bool"
        | b"_Complex" | b"_Generic" | b"_Imaginary" | b"_Noreturn" | b"_Static_assert"
        | b"_Thread_local" => KwOther,
        _ => return None,
    })
}
