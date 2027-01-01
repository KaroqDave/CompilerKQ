//! Supply tokens to the parser, either by scanning source bytes on demand
//! or by pulling from the preprocessor. Both borrow spellings by offset
//! and length.

use crate::diag::Error;
use crate::preprocess::Stream;
use crate::scan;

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
    KwTypeof,
    KwConst,
    KwVolatile,
    KwRestrict,
    KwInline,
    KwNoreturn,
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
    KwAtomic,
    KwThread,
    KwAutoType,
    KwExtension,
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

    Invalid,
    Eof,
    /// External function symbol from a system header.
    Redirect,
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub start: u32,
    pub len: u32,
}

pub fn word_kind(text: &[u8]) -> TokenKind {
    keyword(text).unwrap_or(TokenKind::Ident)
}

pub fn literal_kind(quote: u8) -> TokenKind {
    if quote == b'"' {
        TokenKind::StringLiteral
    } else {
        TokenKind::CharLiteral
    }
}

/// Where a slice starts in the text that it was taken from.
pub fn slice_offset(text: &[u8], slice: &str) -> Option<usize> {
    let range = text.as_ptr_range();
    let start = slice.as_ptr();
    (range.contains(&start)).then(|| start as usize - range.start as usize)
}

pub struct Lexer<'a, 'input> {
    src: &'a [u8],
    pos: usize,
    input: Input<'a, 'input>,
}

enum Input<'a, 'input> {
    Source,
    Stream(&'input mut Stream<'a>),
    Declaration(&'input [Token], u32),
}

impl<'a, 'input> Lexer<'a, 'input> {
    pub fn new(src: &'a [u8]) -> Self {
        assert!(src.len() < u32::MAX as usize);
        Self {
            src,
            pos: 0,
            input: Input::Source,
        }
    }

    pub fn stream(stream: &'input mut Stream<'a>) -> Self {
        Self {
            src: &[],
            pos: 0,
            input: Input::Stream(stream),
        }
    }

    pub fn declaration(src: &'a [u8], base: u32, tokens: &'input [Token]) -> Self {
        Self {
            src,
            pos: 0,
            input: Input::Declaration(tokens, base),
        }
    }

    /// Whether to look for anything that deserves a warning.
    pub fn checks(&self) -> bool {
        matches!(&self.input, Input::Stream(stream) if stream.checks())
    }

    /// A warning is about one token unless it says where the next one starts.
    pub fn warn(&mut self, flag: crate::warnings::Flag, pos: u32, until: Option<u32>, msg: &str) {
        if let Input::Stream(stream) = &mut self.input {
            stream.warn(flag, pos, until, msg);
        }
    }

    /// Where a name is in the input, if it is a slice of it.
    pub fn offset(&self, name: &str) -> Option<u32> {
        match &self.input {
            Input::Source => slice_offset(self.src, name).map(|i| i as u32),
            Input::Stream(stream) => stream.offset(name),
            Input::Declaration(..) => None,
        }
    }

    /// The innermost bracket of this kind that is open at a position.
    pub fn opening(&self, pos: u32, bracket: u8) -> Option<u32> {
        let mut open: Vec<(u8, u32)> = Vec::new();
        self.before(pos, &mut |text, start| {
            let closes = match text {
                b"(" | b"[" | b"{" => return open.push((text[0], start)),
                b")" => b'(',
                b"]" => b'[',
                b"}" => b'{',
                _ => return,
            };
            // Skip what an earlier mistake left open.
            if let Some(i) = open.iter().rposition(|o| o.0 == closes) {
                open.truncate(i);
            }
        });
        open.iter().rfind(|o| o.0 == bracket).map(|o| o.1)
    }

    /// The last byte of the token before a position.
    pub fn end_before(&self, pos: u32) -> Option<u32> {
        let mut end = None;
        self.before(pos, &mut |text, start| {
            end = Some(start + text.len() as u32 - 1);
        });
        end
    }

    fn before(&self, pos: u32, visit: &mut dyn FnMut(&[u8], u32)) {
        self.between(0, pos, visit);
    }

    /// Visits the tokens from the start of one to a position. Words that
    /// follow each other can arrive as one.
    pub fn between(&self, start: u32, pos: u32, visit: &mut dyn FnMut(&[u8], u32)) {
        match &self.input {
            Input::Source => {
                let src = self.src.get(..pos as usize).unwrap_or(self.src);
                let mut lexer = Lexer::new(src);
                lexer.pos = start as usize;
                while let Ok(token) = lexer.next_source_token() {
                    if token.kind == TokenKind::Eof {
                        break;
                    }
                    visit(lexer.bytes(token), token.start);
                }
            }
            Input::Stream(stream) => stream.between(start, pos, visit),
            Input::Declaration(..) => {}
        }
    }

    pub fn hints(&self, start: u32, end: u32) -> Vec<(u32, crate::preprocess::Hint)> {
        match &self.input {
            Input::Stream(stream) => stream.hints(start, end),
            _ => Vec::new(),
        }
    }

    pub fn in_system_header(&self, pos: u32) -> bool {
        matches!(&self.input, Input::Stream(stream) if stream.in_system_header(pos))
    }

    pub fn in_main_file(&self, pos: u32) -> bool {
        matches!(&self.input, Input::Stream(stream) if stream.in_main_file(pos))
    }

    pub fn bytes(&self, token: Token) -> &'a [u8] {
        let start = match &self.input {
            Input::Source => token.start,
            Input::Stream(stream) => return stream.bytes(token),
            Input::Declaration(_, base) => token.start - base,
        };
        &self.src[start as usize..][..token.len as usize]
    }

    pub fn record_alias(&mut self, ty: crate::types::Ty) {
        if let Input::Stream(stream) = &mut self.input {
            stream.record_alias(ty);
        }
    }

    pub fn replay_alias(&self, token: Token) -> Option<(Token, crate::types::Ty)> {
        if let Input::Stream(stream) = &self.input {
            stream.replay_alias(token)
        } else {
            None
        }
    }

    pub fn declaration_start(&mut self, token: Token, base: usize) -> usize {
        match &mut self.input {
            Input::Source => token.start as usize - base,
            Input::Stream(stream) => stream.declaration_start(token),
            Input::Declaration(..) => unreachable!(),
        }
    }

    /// The source line of each row, a code offset and a token position.
    pub fn lines(&self, input: &str, rows: &[(usize, u32)]) -> crate::dwarf::Lines {
        match &self.input {
            Input::Source => crate::dwarf::Lines::from_source(input, self.src, rows),
            Input::Stream(stream) => stream.lines(rows),
            Input::Declaration(..) => unreachable!(),
        }
    }

    pub fn record_input(&mut self) {
        if let Input::Stream(stream) = &mut self.input {
            stream.record();
        }
    }

    // The parser takes a snapshot immediately after each function brace.
    // Raw source and expanded tokens use distinct encodings.
    pub fn save_input(&mut self, start: &mut usize, out: &mut Vec<u8>) {
        match &mut self.input {
            Input::Source => {
                out.push(0);
                out.extend_from_slice(&self.src[*start..self.pos]);
                *start = self.pos;
            }
            Input::Stream(stream) => {
                out.push(1);
                stream.save_tokens(out);
            }
            Input::Declaration(..) => unreachable!(),
        }
    }

    pub fn skip_body(&mut self, start: &mut usize, body: &[u8]) -> Result<bool, Error> {
        match (&mut self.input, body.split_first()) {
            (Input::Source, Some((0, bytes))) if self.src[self.pos..].starts_with(bytes) => {
                self.pos += bytes.len();
                *start = self.pos;
                Ok(true)
            }
            (Input::Stream(stream), Some((1, bytes))) => stream.skip_tokens(bytes),
            _ => Ok(false),
        }
    }

    pub fn peek(&mut self) -> Result<Token, Error> {
        let pos = self.pos;
        let token = self.read(false);
        self.pos = pos;
        token
    }

    pub fn next_token(&mut self) -> Result<Token, Error> {
        self.read(true)
    }

    #[inline]
    fn read(&mut self, advance: bool) -> Result<Token, Error> {
        let token = match &mut self.input {
            Input::Source => {
                let token = self.next_source_token()?;
                if token.kind != TokenKind::Eof {
                    crate::stats::Metric::Tokens.add(1);
                }
                return Ok(token);
            }
            Input::Stream(stream) => stream.read(advance)?,
            Input::Declaration(tokens, base) => {
                let token = tokens.get(self.pos).copied().unwrap_or(Token {
                    kind: TokenKind::Eof,
                    start: *base + self.src.len() as u32,
                    len: 0,
                });
                self.pos += 1;
                token
            }
        };
        match token.kind {
            // Validate only on consumption. A system declaration containing
            // an unknown byte can still be discarded by its probe.
            TokenKind::Invalid => {
                return Err(unexpected(token.start, self.bytes(token)[0]));
            }
            TokenKind::StringLiteral | TokenKind::CharLiteral => {
                let bytes = self.bytes(token);
                let end = literal_end(bytes, literal_prefix(bytes)).map_err(|mut e| {
                    e.pos = e.pos.map(|p| p + token.start);
                    e
                })?;
                if end != bytes.len() {
                    return Err(Error::at(token.start, "invalid string literal"));
                }
            }
            _ => {}
        }
        Ok(token)
    }

    pub(crate) fn next_source_token(&mut self) -> Result<Token, Error> {
        self.skip_trivia()?;
        let start = self.pos;
        let Some(&c) = self.src.get(start) else {
            return Ok(self.token(TokenKind::Eof, start));
        };

        // Single-byte delimiters cannot start longer punctuators.
        let kind = match c {
            b'(' | b')' | b',' | b';' => {
                self.pos += 1;
                match c {
                    b'(' => TokenKind::LParen,
                    b')' => TokenKind::RParen,
                    b',' => TokenKind::Comma,
                    _ => TokenKind::Semi,
                }
            }
            b'"' | b'\'' => {
                self.pos = literal_end(self.src, start)?;
                literal_kind(c)
            }
            b'L' | b'u' | b'U' if literal_prefix(&self.src[start..]) != 0 => {
                let quote = start + literal_prefix(&self.src[start..]);
                self.pos = literal_end(self.src, quote)?;
                literal_kind(self.src[quote])
            }
            b'0'..=b'9' => self.number(),
            b'.' if self.src.get(start + 1).is_some_and(u8::is_ascii_digit) => self.number(),
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                self.skip_word();
                word_kind(&self.src[start..self.pos])
            }
            _ => match Self::punctuator(&self.src[start..]) {
                Some((kind, len)) => {
                    self.pos += len;
                    kind
                }
                None => return Err(unexpected(self.pos as u32, c)),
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

    /// The punctuator at the start of a nonempty slice and its
    /// length. The longest one wins: `<<=` before `<<` before `<`.
    pub fn punctuator(src: &[u8]) -> Option<(TokenKind, usize)> {
        use TokenKind::*;
        let c = src[0];
        let next = src.get(1).copied();
        let after = src.get(2).copied();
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

    fn number(&mut self) -> TokenKind {
        self.pos += 1;
        loop {
            self.skip_word();
            match self.src.get(self.pos) {
                Some(b'.') => {}
                Some(b'+' | b'-')
                    if matches!(self.src[self.pos - 1], b'e' | b'E' | b'p' | b'P') => {}
                _ => break,
            }
            self.pos += 1;
        }
        TokenKind::Number
    }

    /// Advances over letters, digits and underscores.
    fn skip_word(&mut self) {
        self.pos += scan::word_len(&self.src[self.pos..]);
    }

    fn skip_comment(&mut self, line: bool) -> Result<(), Error> {
        let start = self.pos;
        self.pos += 2;
        let rest = &self.src[self.pos..];
        self.pos += if line {
            scan::physical_line(rest).0
        } else {
            scan::block_end(rest).ok_or_else(|| Error::at(start as u32, "unterminated comment"))?
        };
        Ok(())
    }

    /// Skips whitespace and comments.
    fn skip_trivia(&mut self) -> Result<(), Error> {
        // Usually at most one space separates two tokens.
        self.pos += usize::from(self.src.get(self.pos) == Some(&b' '));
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

fn literal_prefix(bytes: &[u8]) -> usize {
    match bytes {
        [b'L' | b'u' | b'U', b'\'' | b'"', ..] => 1,
        [b'u', b'8', b'"', ..] => 2,
        _ => 0,
    }
}

fn literal_end(src: &[u8], start: usize) -> Result<usize, Error> {
    let quote = src[start];
    let mut escaped = false;
    for (i, &c) in src.iter().enumerate().skip(start + 1) {
        match c {
            b'\n' | b'\r' => break,
            0 => return Err(unexpected(i as u32, c)),
            _ if c == quote && !escaped => {
                if let Err(e) = std::str::from_utf8(&src[start..i]) {
                    return Err(Error::at(
                        (start + e.valid_up_to()) as u32,
                        "invalid UTF-8 in literal",
                    ));
                }
                return Ok(i + 1);
            }
            _ => escaped = c == b'\\' && !escaped,
        }
    }
    let msg = if quote == b'"' {
        "unterminated string literal"
    } else {
        "unterminated character constant"
    };
    Err(Error::at(start as u32, msg))
}

fn unexpected(pos: u32, c: u8) -> Error {
    match c {
        _ if c.is_ascii_graphic() => Error::at(pos, format!("unexpected '{}'", c as char)),
        _ => Error::at(pos, format!("unexpected byte 0x{c:02X}")),
    }
}

pub fn character(bytes: &[u8], token: Token) -> Result<i32, Error> {
    if bytes[0] == b'\'' {
        // Like gcc, shift each further character of 'abcd' in from the
        // right. A single one is a char, which is signed.
        let mut count = 0;
        let mut value = 0;
        decode_literal(bytes, token, |byte| {
            count += 1;
            value = value << 8 | i32::from(byte);
        })?;
        return Ok(if count == 1 {
            i32::from(value as i8)
        } else {
            value
        });
    }
    let mut units = Vec::new();
    decode_wide(bytes, token, |unit| units.push(unit))?;
    let [value] = units[..] else {
        return Err(Error::at(token.start, "expected a single wide character"));
    };
    Ok(value as i32)
}

/// Decodes one token with an L, u or U prefix into units of 32 bits, or 16
/// bits after u. Numeric escapes are units and anything else a character.
pub fn decode_wide(spelling: &[u8], token: Token, mut emit: impl FnMut(u32)) -> Result<(), Error> {
    let short = spelling[0] == b'u';
    let body = std::str::from_utf8(&spelling[2..spelling.len() - 1]).expect("checked literal");
    let mut rest = body;
    while let Some(mut c) = rest.chars().next() {
        let pos = token.start + (2 + body.len() - rest.len()) as u32;
        let mut len = c.len_utf8();
        if c == '\\' {
            let (skip, limit, radix) = match rest.as_bytes()[1] {
                b'x' => (2, rest.len(), 16),
                b'0'..=b'7' => (1, 3, 8),
                b'u' => (6, 0, 0),
                b'U' => (10, 0, 0),
                _ => (2, 0, 0),
            };
            if limit != 0 {
                let digits = rest[skip..].chars().take(limit);
                len = skip + digits.take_while(|d| d.is_digit(radix)).count();
                let unit = u32::from_str_radix(&rest[skip..len], radix)
                    .ok()
                    .filter(|&n| !short || n <= 0xFFFF)
                    .ok_or_else(|| Error::at(pos, "invalid numeric escape sequence"))?;
                emit(unit);
                rest = &rest[len..];
                continue;
            }
            // Any other escape names one character, as in a plain string.
            let escape = rest.get(..skip).unwrap_or(rest);
            let mut bytes = Vec::new();
            let literal = Token {
                kind: TokenKind::StringLiteral,
                start: pos - 1,
                len: token.len,
            };
            decode_literal(format!("\"{escape}\"").as_bytes(), literal, |b| {
                bytes.push(b);
            })?;
            let text = String::from_utf8(bytes).expect("a character");
            c = text.chars().next().expect("a character");
            len = escape.len();
        }
        if short {
            for &unit in &*c.encode_utf16(&mut [0; 2]) {
                emit(unit.into());
            }
        } else {
            emit(c.into());
        }
        rest = &rest[len..];
    }
    Ok(())
}

/// Decode one quoted token. Adjacent strings share a single terminator,
/// which the parser adds after concatenation.
pub fn decode_literal(
    spelling: &[u8],
    token: Token,
    mut emit: impl FnMut(u8),
) -> Result<(), Error> {
    let prefix = literal_prefix(spelling);
    let start = token.start as usize + prefix;
    let body = &spelling[prefix + 1..spelling.len() - 1];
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
            b'e' | b'E' => 27,
            b'v' => 11,
            b'u' | b'U' => {
                let digits = if code == b'u' { 4 } else { 8 };
                let mut value = 0;
                for _ in 0..digits {
                    let Some(digit) = body.get(i).and_then(|&b| (b as char).to_digit(16)) else {
                        return Err(Error::at(
                            pos,
                            format!(
                                "expected {digits} hexadecimal digits in universal character name"
                            ),
                        ));
                    };
                    value = value * 16 + digit;
                    i += 1;
                }
                let ch = char::from_u32(value)
                    .ok_or_else(|| Error::at(pos, "invalid Unicode scalar value"))?;
                let mut buf = [0; 4];
                let bytes = ch.encode_utf8(&mut buf).as_bytes();
                count += bytes.len() - 1;
                for &byte in bytes {
                    emit(byte);
                }
                continue;
            }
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
            1..=4 => {}
            _ => return Err(Error::at(token.start, "character constant is too long")),
        }
    }
    Ok(())
}

/// The keywords that a misspelt word can be.
pub const KEYWORDS: [&str; 33] = [
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else",
    "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register",
    "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef",
    "union", "unsigned", "void", "while",
];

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
        b"const" | b"__const" | b"__const__" => KwConst,
        b"default" => KwDefault,
        b"double" => KwDouble,
        b"enum" => KwEnum,
        b"float" => KwFloat,
        b"goto" => KwGoto,
        b"inline" | b"__inline" | b"__inline__" => KwInline,
        b"_Noreturn" => KwNoreturn,
        b"long" => KwLong,
        b"restrict" => KwRestrict,
        b"short" => KwShort,
        b"signed" | b"__signed__" => KwSigned,
        b"sizeof" => KwSizeof,
        b"static" => KwStatic,
        b"switch" => KwSwitch,
        b"typeof" | b"__typeof__" | b"__typeof" => KwTypeof,
        b"typedef" => KwTypedef,
        b"union" => KwUnion,
        b"unsigned" => KwUnsigned,
        b"volatile" | b"__volatile" | b"__volatile__" => KwVolatile,
        b"_Alignof" | b"__alignof__" | b"__alignof" => KwAlignof,
        b"_Bool" => KwBool,
        b"_Generic" => KwGeneric,
        b"_Static_assert" => KwStaticAssert,
        b"__builtin_va_list" => KwVaList,
        b"_Atomic" => KwAtomic,
        b"_Thread_local" | b"__thread" => KwThread,
        b"__auto_type" => KwAutoType,
        b"__extension__" => KwExtension,
        b"_Alignas" | b"_Complex" | b"_Imaginary" | b"__int128" | b"__int128_t"
        | b"__uint128_t" => KwOther,
        _ => return None,
    })
}
