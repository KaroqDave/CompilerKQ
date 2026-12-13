//! Turns source bytes into tokens, on demand.
//!
//! Tokens carry no text of their own, only a position and length in the
//! source, so lexing allocates nothing.

use crate::diag::Error;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TokenKind {
    Ident,
    /// A preprocessing number, not yet converted to a value.
    Number,
    StringLiteral,
    CharLiteral,

    KwBreak,
    KwChar,
    KwContinue,
    KwDo,
    KwElse,
    KwExtern,
    KwFor,
    KwIf,
    KwInt,
    KwReturn,
    KwStruct,
    KwVoid,
    KwWhile,
    KwSigned,
    KwUnsigned,
    KwLong,
    KwShort,
    KwDouble,
    KwFloat,
    KwBool,
    KwUnion,
    KwEnum,
    KwTypedef,
    KwConst,
    KwVolatile,
    KwRestrict,
    KwInline,
    KwStatic,
    KwSizeof,
    KwAlignof,
    KwSwitch,
    KwCase,
    KwDefault,
    KwGoto,
    KwStaticAssert,
    KwVaList,
    KwGeneric,
    KwAuto,
    KwRegister,
    /// A C keyword that the parser has no use for yet.
    KwOther,

    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Dot,
    Ellipsis,
    Arrow,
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

#[derive(Clone)]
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
            b'"' | b'\'' => self.literal(c)?,
            b'0'..=b'9' => self.number(),
            b'.' if self.src.get(start + 1).is_some_and(u8::is_ascii_digit) => self.number(),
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
            (b'[', _) => (LBracket, 1),
            (b']', _) => (RBracket, 1),
            (b'.', Some(b'.')) if after == Some(b'.') => (Ellipsis, 3),
            (b'.', _) => (Dot, 1),
            (b';', _) => (Semi, 1),
            (b',', _) => (Comma, 1),
            (b'?', _) => (Question, 1),
            (b':', _) => (Colon, 1),
            (b'~', _) => (Tilde, 1),
            (b'+', Some(b'+')) => (PlusPlus, 2),
            (b'+', Some(b'=')) => (PlusEq, 2),
            (b'+', _) => (Plus, 1),
            (b'-', Some(b'-')) => (MinusMinus, 2),
            (b'-', Some(b'>')) => (Arrow, 2),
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
            _ if c.is_ascii_graphic() => Error::at(pos, format!("unexpected '{}'", c as char)),
            _ => Error::at(pos, format!("unexpected byte 0x{c:02X}")),
        }
    }

    fn literal(&mut self, quote: u8) -> Result<TokenKind, Error> {
        let start = self.pos;
        self.pos += 1;
        let mut escaped = false;
        while let Some(&c) = self.src.get(self.pos) {
            match c {
                b'\n' | b'\r' => break,
                0 | 0x80..=0xff => return Err(self.unexpected(c)),
                _ if c == quote && !escaped => {
                    self.pos += 1;
                    return Ok(if quote == b'"' {
                        TokenKind::StringLiteral
                    } else {
                        TokenKind::CharLiteral
                    });
                }
                _ => escaped = c == b'\\' && !escaped,
            }
            self.pos += 1;
        }
        let msg = if quote == b'"' {
            "unterminated string literal"
        } else {
            "unterminated character constant"
        };
        Err(Error::at(start as u32, msg))
    }

    fn number(&mut self) -> TokenKind {
        self.pos += 1;
        while let Some(&c) = self.src.get(self.pos) {
            if !(c.is_ascii_alphanumeric()
                || matches!(c, b'_' | b'.')
                || matches!(c, b'+' | b'-')
                    && matches!(self.src[self.pos - 1], b'e' | b'E' | b'p' | b'P'))
            {
                break;
            }
            self.pos += 1;
        }
        TokenKind::Number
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

    fn skip_comment(&mut self, line: bool) -> Result<(), Error> {
        let start = self.pos;
        self.pos += 2;
        while let Some(&c) = self.src.get(self.pos) {
            match c {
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

/// Decode one quoted token. Adjacent strings share a single terminator,
/// which the parser adds after concatenation.
pub fn decode_literal(src: &[u8], token: Token, mut emit: impl FnMut(u8)) -> Result<(), Error> {
    let start = token.start as usize;
    let body = &src[start + 1..start + token.len as usize - 1];
    let mut count = 0;
    let mut i = 0;
    while i < body.len() {
        let c = body[i];
        i += 1;
        count += 1;
        if c != b'\\' {
            emit(c);
            continue;
        }
        let pos = (start + i) as u32;
        // A final backslash would have escaped the closing quote.
        let code = body[i];
        i += 1;
        emit(match code {
            b'\'' | b'"' | b'?' | b'\\' => code,
            b'a' => 7,
            b'b' => 8,
            b'f' => 12,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'v' => 11,
            b'x' | b'0'..=b'7' => {
                // Hex escapes consume all following digits; octal stops at three.
                let (base, limit) = if code == b'x' {
                    if !body.get(i).is_some_and(u8::is_ascii_hexdigit) {
                        return Err(Error::at(pos, "expected a hexadecimal digit after '\\x'"));
                    }
                    (16, body.len())
                } else {
                    i -= 1;
                    (8, (i + 3).min(body.len()))
                };
                let mut value = 0;
                while i < limit {
                    let Some(digit) = (body[i] as char).to_digit(base) else {
                        break;
                    };
                    value = value * base + digit;
                    if value > 255 {
                        return Err(Error::at(pos, "escape sequence exceeds 255"));
                    }
                    i += 1;
                }
                value as u8
            }
            _ => {
                return Err(Error::at(
                    pos,
                    format!("unknown escape sequence '\\{}'", code as char),
                ));
            }
        });
    }
    if token.kind == TokenKind::CharLiteral {
        match count {
            0 => return Err(Error::at(token.start, "empty character constant")),
            1 => {}
            _ => {
                return Err(Error::at(
                    token.start,
                    "multi-character constants are not supported yet",
                ));
            }
        }
    }
    Ok(())
}

fn keyword(word: &[u8]) -> Option<TokenKind> {
    use TokenKind::*;
    Some(match word {
        b"break" => KwBreak,
        b"char" => KwChar,
        b"continue" => KwContinue,
        b"do" => KwDo,
        b"else" => KwElse,
        b"extern" => KwExtern,
        b"for" => KwFor,
        b"if" => KwIf,
        b"int" => KwInt,
        b"return" => KwReturn,
        b"struct" => KwStruct,
        b"void" => KwVoid,
        b"while" => KwWhile,
        b"auto" => KwAuto,
        b"register" => KwRegister,
        b"case" => KwCase,
        b"const" => KwConst,
        b"default" => KwDefault,
        b"double" => KwDouble,
        b"enum" => KwEnum,
        b"float" => KwFloat,
        b"goto" => KwGoto,
        b"inline" => KwInline,
        b"long" => KwLong,
        b"restrict" => KwRestrict,
        b"short" => KwShort,
        b"signed" => KwSigned,
        b"sizeof" => KwSizeof,
        b"static" => KwStatic,
        b"switch" => KwSwitch,
        b"typedef" => KwTypedef,
        b"union" => KwUnion,
        b"unsigned" => KwUnsigned,
        b"volatile" => KwVolatile,
        b"_Alignof" => KwAlignof,
        b"_Bool" => KwBool,
        b"_Generic" => KwGeneric,
        b"_Static_assert" => KwStaticAssert,
        b"__builtin_va_list" => KwVaList,
        b"_Alignas" | b"_Atomic" | b"_Complex" | b"_Imaginary" | b"_Noreturn"
        | b"_Thread_local" => KwOther,
        _ => return None,
    })
}
