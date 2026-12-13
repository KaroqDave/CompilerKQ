//! Translation phases 2 and 3: splice physical lines before looking for
//! comments. Keep the original position of each run, including after a splice.

use super::{Failure, Group, Loc, Token};

pub(super) fn first_word(text: &str) -> &str {
    let end = text
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(text.len());
    &text[..end]
}

pub(super) fn is_ident(s: &str) -> bool {
    let mut bytes = s.bytes();
    bytes
        .next()
        .is_some_and(|c| c == b'_' || c.is_ascii_alphabetic())
        && bytes.all(|c| c == b'_' || c.is_ascii_alphanumeric())
}

fn punct(s: &str) -> usize {
    for p in [
        "%:%:", "...", "<<=", ">>=", "##", "->", "++", "--", "<<", ">>", "<=", ">=", "==", "!=",
        "&&", "||", "*=", "/=", "%=", "+=", "-=", "&=", "^=", "|=", "<:", ":>", "<%", "%>", "%:",
    ] {
        if s.starts_with(p) {
            return p.len();
        }
    }
    s.chars().next().unwrap().len_utf8()
}

pub(super) fn tokenize(line: &str, loc: Loc) -> Result<Vec<Token>, Failure> {
    let mut out = Vec::new();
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
        if matches!(b[i], b'L' | b'U' | b'u') && matches!(b.get(i + 1), Some(b'\'' | b'"')) {
            i += 1;
        } else if b[i..].starts_with(b"u8\"") {
            i += 2;
        }
        let c = b[i];
        if c.is_ascii_alphabetic() || c == b'_' {
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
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
        } else if matches!(c, b'\'' | b'"') {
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
        } else {
            i += punct(&line[i..]);
        }
        out.push(Token::new(&line[start..i], before != start, at));
    }
    Ok(out)
}

pub(super) struct Lines<'a> {
    rest: &'a str,
    file: usize,
    pub line: u32,
    block: Option<Loc>,
    buffer: Vec<u8>,
    runs: Vec<(usize, u32)>,
}

impl<'a> Lines<'a> {
    pub fn new(rest: &'a str, file: usize) -> Self {
        Self {
            rest,
            file,
            line: 1,
            block: None,
            buffer: Vec::new(),
            runs: Vec::new(),
        }
    }

    fn location(&self, pos: usize) -> Loc {
        let i = self.runs.partition_point(|&(start, _)| start <= pos) - 1;
        let (start, line) = self.runs[i];
        Loc {
            file: self.file,
            line,
            column: 1 + (pos - start) as u32,
        }
    }

    pub fn next(&mut self, group: Option<&Group>) -> Result<Option<Vec<Token>>, Failure> {
        if self.rest.is_empty() {
            if let Some(loc) = self.block {
                return Err(Failure::at(loc, "unterminated comment"));
            }
            return Ok(None);
        }
        self.buffer.clear();
        self.runs.clear();
        while !self.rest.is_empty() {
            self.runs.push((self.buffer.len(), self.line));
            let end = self.rest.find(['\n', '\r']).unwrap_or(self.rest.len());
            let (part, tail) = self.rest.split_at(end);
            self.line += 1;
            self.rest = if tail.is_empty() {
                tail
            } else {
                tail.strip_prefix("\r\n").unwrap_or(&tail[1..])
            };
            if !tail.is_empty() && part.ends_with('\\') {
                self.buffer
                    .extend_from_slice(&part.as_bytes()[..part.len() - 1]);
            } else {
                self.buffer.extend_from_slice(part.as_bytes());
                break;
            }
        }
        // Replace comment bytes by spaces to retain columns and prevent
        // adjacent preprocessing tokens from merging.
        let mut i = 0;
        let mut quote = None;
        while i < self.buffer.len() {
            let c = self.buffer[i];
            let next = self.buffer.get(i + 1).copied();
            if self.block.is_some() {
                self.buffer[i] = b' ';
                if c == b'*' && next == Some(b'/') {
                    self.block = None;
                    i += 1;
                    self.buffer[i] = b' ';
                }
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
        let line = std::str::from_utf8(&self.buffer).expect("comments replaced by ASCII spaces");
        let trimmed = line.trim_start();
        let active = group.is_none_or(|g| g.active);
        let mut raw = None;
        let mut input = line;
        if let Some(rest) = trimmed
            .strip_prefix('#')
            .or_else(|| trimmed.strip_prefix("%:"))
        {
            let rest = rest.trim_start();
            let name = first_word(rest);
            let end = line.len() - rest.len() + name.len();
            // Skipped groups need only their nesting directives. An #elif
            // condition matters only if its branch could still be selected.
            match name {
                "elif" if group.is_some_and(|g| !g.parent || g.taken) => input = &line[..end],
                "elif" | "else" | "endif" => {}
                "if" | "ifdef" | "ifndef" if !active => input = &line[..end],
                _ if !active => return Ok(Some(Vec::new())),
                "error" | "warning" | "pragma" => {
                    input = &line[..end];
                    let text = line[end..].trim_start();
                    if !text.is_empty() {
                        raw = Some(Token::new(
                            text.trim_end(),
                            true,
                            self.location(line.len() - text.len()),
                        ));
                    }
                }
                _ => {}
            }
        } else if !active {
            return Ok(Some(Vec::new()));
        }
        let base = Loc {
            file: self.file,
            line: self.runs[0].1,
            column: 1,
        };
        let mut tokens = tokenize(input, base)
            .map_err(|e| Failure::at(self.location((e.loc.column - 1) as usize), e.msg))?;
        if self.runs.len() > 1 {
            for token in &mut tokens {
                token.loc = self.location((token.loc.column - 1) as usize);
            }
        }
        tokens.extend(raw);
        Ok(Some(tokens))
    }
}
