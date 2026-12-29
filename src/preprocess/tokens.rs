//! Translate trigraphs, splice physical lines and replace comments in that
//! order. Keep the original position of each run for diagnostics.

use super::{Failure, Group, Loc, Token};
use crate::lexer::{self, TokenKind};
use crate::scan;
use std::sync::Arc;

// Arc<str> already needs two words plus the enum tag. Use the same
// space for short spellings, including punctuation and most identifiers.
const INLINE: usize = 22;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Spelling {
    Short { len: u8, bytes: [u8; INLINE] },
    Long(Arc<str>),
}

impl Spelling {
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Short { len, bytes } => &bytes[..*len as usize],
            Self::Long(s) => s.as_bytes(),
        }
    }
}

impl From<&str> for Spelling {
    fn from(s: &str) -> Self {
        if s.len() > INLINE {
            return Self::Long(Arc::from(s));
        }
        let mut bytes = [0; INLINE];
        if s.len() == 1 {
            bytes[0] = s.as_bytes()[0];
        } else {
            bytes[..s.len()].copy_from_slice(s.as_bytes());
        }
        Self::Short {
            len: s.len() as u8,
            bytes,
        }
    }
}

impl From<String> for Spelling {
    fn from(s: String) -> Self {
        Self::from(s.as_str())
    }
}

impl std::ops::Deref for Spelling {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Self::Short { len, bytes } => std::str::from_utf8(&bytes[..*len as usize]).unwrap(),
            Self::Long(s) => s,
        }
    }
}

impl AsRef<str> for Spelling {
    fn as_ref(&self) -> &str {
        self
    }
}

impl std::borrow::Borrow<[u8]> for Spelling {
    fn borrow(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl std::hash::Hash for Spelling {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.as_bytes().hash(state);
    }
}

impl std::fmt::Display for Spelling {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self)
    }
}

// Header identifiers are often long. Classify each byte once, including
// the digits and underscores that can follow the first letter.
fn word_len(bytes: &[u8]) -> usize {
    const WORD: [bool; 256] = {
        let mut table = [false; 256];
        let mut i = 0;
        while i < table.len() {
            table[i] = (i as u8).is_ascii_alphanumeric() || i == b'_' as usize;
            i += 1;
        }
        table
    };
    bytes
        .iter()
        .position(|&b| !WORD[b as usize])
        .unwrap_or(bytes.len())
}

pub(super) fn first_word(text: &str) -> &str {
    &text[..word_len(text.as_bytes())]
}

pub(super) fn is_ident(s: &str) -> bool {
    let Some((&first, rest)) = s.as_bytes().split_first() else {
        return false;
    };
    (first == b'_' || first.is_ascii_alphabetic()) && word_len(rest) == rest.len()
}

pub(super) fn punct(s: &str) -> (TokenKind, usize) {
    use TokenKind::*;
    match s.as_bytes() {
        [b'%', b':', b'%', b':', ..] => (Invalid, 4),
        [b'#', b'#', ..] | [b'%', b':', ..] => (Invalid, 2),
        [b'<', b':', ..] => (LBracket, 2),
        [b':', b'>', ..] => (RBracket, 2),
        [b'<', b'%', ..] => (LBrace, 2),
        [b'%', b'>', ..] => (RBrace, 2),
        bytes => lexer::Lexer::punctuator(bytes)
            .unwrap_or_else(|| (Invalid, s.chars().next().unwrap().len_utf8())),
    }
}

pub(super) fn tokenize(line: &str, loc: Loc) -> Result<Vec<Token>, Failure> {
    let mut out = Vec::new();
    tokenize_into(line, loc, &mut out)?;
    Ok(out)
}

fn tokenize_into(line: &str, loc: Loc, out: &mut Vec<Token>) -> Result<(), Failure> {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let before = i;
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == 11) {
            i += 1;
        }
        if i == b.len() {
            break;
        }
        let start = i;
        let at = Loc {
            column: loc.column + start as u32,
            ..loc
        };
        // Prefixes are part of the preprocessing token, including when
        // created by token pasting. The C lexer rejects unsupported widths.
        if matches!(b[i], b'L' | b'U' | b'u') {
            if matches!(b.get(i + 1), Some(b'\'' | b'"')) {
                i += 1;
            } else if b[i..].starts_with(b"u8\"") {
                i += 2;
            }
        }
        let c = b[i];
        let kind = if c.is_ascii_alphabetic() || c == b'_' {
            i += 1 + word_len(&b[i + 1..]);
            TokenKind::Ident
        } else if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            i += 1;
            while i < b.len()
                && (b[i].is_ascii_alphanumeric()
                    || matches!(b[i], b'_' | b'.')
                    || (matches!(b[i], b'+' | b'-')
                        && matches!(b[i - 1], b'e' | b'E' | b'p' | b'P')))
            {
                i += 1;
            }
            TokenKind::Number
        } else if matches!(c, b'\'' | b'"') {
            let unsupported_prefix = i == start + 1 && !(b[start] == b'L' && c == b'\'');
            i += 1;
            loop {
                if i >= b.len() {
                    return Err(Failure::at(
                        at,
                        if c == b'"' {
                            "unterminated string literal"
                        } else {
                            "unterminated character constant"
                        },
                    ));
                }
                let ch = b[i];
                i += 1;
                if ch == c {
                    break;
                }
                if ch == b'\\' {
                    i += 1;
                }
            }
            if unsupported_prefix {
                TokenKind::Invalid
            } else {
                lexer::literal_kind(c)
            }
        } else {
            let (kind, len) = punct(&line[i..]);
            i += len;
            kind
        };
        out.push(Token::new(kind, &line[start..i], before != start, at));
    }
    Ok(())
}

pub(super) struct Lines {
    pub pos: usize,
    pub file: u32,
    pub line: u32,
    pub block: Option<Loc>,
    buffer: Vec<u8>,
    // Buffer offset, physical line and starting column.
    runs: Vec<(usize, u32, u32)>,
}

impl Lines {
    pub fn new(file: u32) -> Self {
        Self {
            pos: 0,
            file,
            line: 1,
            block: None,
            buffer: Vec::new(),
            runs: Vec::new(),
        }
    }

    fn location(&self, pos: usize) -> Loc {
        let i = self.runs.partition_point(|&(start, ..)| start <= pos) - 1;
        let (start, line, column) = self.runs[i];
        Loc {
            file: self.file,
            line,
            column: column + (pos - start) as u32,
        }
    }

    fn append_translated(&mut self, part: &[u8]) {
        let mut start = 0;
        let mut i = 0;
        while i + 2 < part.len() {
            if part[i..].starts_with(b"??") {
                let replacement = match part[i + 2] {
                    b'=' => b'#',
                    b'/' => b'\\',
                    b'\'' => b'^',
                    b'(' => b'[',
                    b')' => b']',
                    b'!' => b'|',
                    b'<' => b'{',
                    b'>' => b'}',
                    b'-' => b'~',
                    _ => {
                        i += 1;
                        continue;
                    }
                };
                self.buffer.extend_from_slice(&part[start..i]);
                self.buffer.push(replacement);
                i += 3;
                start = i;
                self.runs
                    .push((self.buffer.len(), self.line - 1, i as u32 + 1));
            } else {
                i += 1;
            }
        }
        self.buffer.extend_from_slice(&part[start..]);
    }

    pub fn read<'a>(&'a mut self, text: &'a str) -> LogicalLine<'a> {
        let mut rest = &text[self.pos..];
        self.buffer.clear();
        self.runs.clear();
        // A block comment is one space, even across physical newlines.
        // Splice each successive line before searching it for the close.
        while !rest.is_empty() {
            let mut i = self.buffer.len();
            while !rest.is_empty() {
                self.runs.push((self.buffer.len(), self.line, 1));
                let (end, special) = scan::physical_line(rest.as_bytes());
                let (part, tail) = rest.split_at(end);
                self.line += 1;
                rest = if tail.is_empty() {
                    tail
                } else {
                    tail.strip_prefix("\r\n").unwrap_or(&tail[1..])
                };
                self.pos = text.len() - rest.len();
                let splice = if tail.is_empty() {
                    None
                } else {
                    part.strip_suffix('\\').or_else(|| part.strip_suffix("??/"))
                };
                let part = splice.unwrap_or(part);
                // A line inside a block comment needs no copy or source
                // mapping if it cannot close the comment. A splice can
                // split the closing delimiter, so keep those lines together.
                if self.block.is_some() && !special && splice.is_none() && self.buffer.len() == i {
                    self.runs.pop();
                    break;
                }
                if special && part.contains("??") {
                    self.append_translated(part.as_bytes());
                } else {
                    if splice.is_none() && self.runs.len() == 1 {
                        if !special {
                            return self.logical(part);
                        }
                        // A whole-line comment contributes no tokens. Use
                        // the first closing delimiter, even if more follow.
                        let trimmed = part.trim_ascii_start();
                        if trimmed.starts_with("//")
                            || trimmed.strip_prefix("/*").is_some_and(|body| {
                                scan::block_end(body.as_bytes()) == Some(body.len())
                            })
                        {
                            return self.logical("");
                        }
                    }
                    self.buffer.extend_from_slice(part.as_bytes());
                }
                if splice.is_none() {
                    break;
                }
            }
            // Replace comment bytes by spaces to retain columns and prevent
            // adjacent preprocessing tokens from merging.
            let mut quote = None;
            while i < self.buffer.len() {
                let c = self.buffer[i];
                let next = self.buffer.get(i + 1).copied();
                if self.block.is_some() {
                    let Some(end) = scan::block_end(&self.buffer[i..]) else {
                        self.buffer.truncate(i);
                        // Splices and trigraphs inside the discarded text
                        // may have started runs beyond the new buffer end.
                        self.runs
                            .truncate(self.runs.partition_point(|&(start, ..)| start <= i));
                        break;
                    };
                    self.block = None;
                    // A trailing comment has no following token whose
                    // column or leading whitespace we need to preserve.
                    if i + end == self.buffer.len() {
                        self.buffer.truncate(i);
                        break;
                    }
                    self.buffer[i..i + end].fill(b' ');
                    i += end;
                    continue;
                } else if let Some(q) = quote {
                    if c == b'\\' {
                        i += 1;
                    } else if c == q {
                        quote = None;
                    }
                } else if matches!(c, b'\'' | b'"') {
                    quote = Some(c);
                } else if c == b'/' && next == Some(b'/') {
                    self.buffer.truncate(i);
                    break;
                } else if c == b'/' && next == Some(b'*') {
                    self.block = Some(self.location(i));
                    self.buffer[i..i + 2].fill(b' ');
                    i += 1;
                }
                i += 1;
            }
            if self.block.is_none() {
                break;
            }
        }
        self.logical(std::str::from_utf8(&self.buffer).expect("comments replaced by ASCII spaces"))
    }

    fn logical<'a>(&'a self, text: &'a str) -> LogicalLine<'a> {
        let trimmed = text.trim_start();
        let Some(directive) = trimmed
            .strip_prefix('#')
            .or_else(|| trimmed.strip_prefix("%:"))
        else {
            return LogicalLine {
                lines: self,
                text,
                kind: LineKind::Other,
                prefix: None,
                end: 0,
            };
        };
        let rest = directive.trim_start();
        let name = first_word(rest);
        let kind = match name {
            "if" | "ifdef" | "ifndef" => LineKind::If,
            "elif" => LineKind::Elif,
            "else" | "endif" => LineKind::Always,
            "error" | "warning" | "pragma" => LineKind::Raw,
            _ => LineKind::Other,
        };
        // Classification already located both prefix tokens. Preserve
        // their offsets for the scanner. Unusual spelling and whitespace
        // still go through the general tokeniser.
        let mark = text.len() - trimmed.len();
        let word = text.len() - rest.len();
        let prefix = (trimmed.starts_with('#')
            && name.len() > 2
            && name.as_bytes()[0].is_ascii_alphabetic()
            && text[..word].is_ascii())
        .then_some((mark, word));
        LogicalLine {
            prefix,
            lines: self,
            text,
            kind,
            end: text.len() - rest.len() + name.len(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum LineKind {
    If,
    Elif,
    Always,
    Raw,
    Other,
}

pub(super) enum Selection {
    Skip,
    Prefix,
    Full,
}

impl LineKind {
    // In a skipped group only nesting matters. An #elif condition matters
    // only if its branch could still be selected.
    pub fn select(self, group: Option<&Group>) -> Selection {
        let active = group.is_none_or(|g| g.active);
        match self {
            Self::Elif if group.is_some_and(|g| !g.parent || g.taken) => Selection::Prefix,
            Self::Elif | Self::Always => Selection::Full,
            Self::If if !active => Selection::Prefix,
            _ if !active => Selection::Skip,
            _ => Selection::Full,
        }
    }
}

pub(super) struct LogicalLine<'a> {
    lines: &'a Lines,
    text: &'a str,
    pub kind: LineKind,
    prefix: Option<(usize, usize)>,
    end: usize,
}

impl LogicalLine<'_> {
    pub fn scan(&self, selection: Selection, tokens: &mut Vec<Token>) -> Result<(), Failure> {
        let line = self.text;
        let mut raw = None;
        let input = match selection {
            Selection::Skip => return Ok(()),
            Selection::Prefix => &line[..self.end],
            Selection::Full if matches!(self.kind, LineKind::Raw) => {
                let text = line[self.end..].trim_start();
                if !text.is_empty() {
                    raw = Some(Token::new(
                        TokenKind::Invalid,
                        text.trim_end(),
                        true,
                        self.lines.location(line.len() - text.len()),
                    ));
                }
                &line[..self.end]
            }
            Selection::Full => line,
        };
        let base = Loc {
            file: self.lines.file,
            line: self.lines.runs[0].1,
            column: 1,
        };
        let start = tokens.len();
        // A skipped conditional may still need the directive prefix even
        // when tokenising the rest of the line failed.
        let result = if let Some((mark, word)) = self.prefix {
            let at = |offset| Loc {
                column: 1 + offset as u32,
                ..base
            };
            tokens.push(Token::new(TokenKind::Invalid, "#", mark != 0, at(mark)));
            tokens.push(Token::new(
                TokenKind::Ident,
                &input[word..self.end],
                word != mark + 1,
                at(word),
            ));
            tokenize_into(&input[self.end..], at(self.end), tokens)
        } else {
            tokenize_into(input, base, tokens)
        };
        if self.lines.runs.len() > 1 {
            for token in &mut tokens[start..] {
                token.loc = self.lines.location((token.loc.column - 1) as usize);
            }
        }
        result.map_err(|e| Failure::at(self.lines.location((e.loc.column - 1) as usize), e.msg))?;
        tokens.extend(raw);
        Ok(())
    }
}
