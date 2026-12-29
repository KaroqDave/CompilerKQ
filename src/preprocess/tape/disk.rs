//! Store logical lines before conditional selection. Lengths let readers
//! jump over inactive lines without unpacking their tokens.

use super::{Failure, Group, LineKind, Lines, Loc, Page, Selection, Token};
use crate::cache::{self, checksum};
use crate::lexer::TokenKind;
use crate::preprocess::tokens::punct;
use crate::stats::Metric;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub(super) struct Store {
    dir: PathBuf,
    stamp: Vec<u8>,
}

impl Store {
    pub fn new(dir: &Path) -> Option<Self> {
        Some(Self {
            dir: dir.to_owned(),
            stamp: cache::header(b"kqcc-header\x01").ok()?,
        })
    }

    pub fn path(&self, path: &Path) -> PathBuf {
        let id = checksum(path.as_os_str().as_encoded_bytes());
        self.dir.join(format!("{id:016x}.header"))
    }

    pub fn load(&self, path: &Path, text: &str) -> Option<Saved> {
        let Ok(bytes) = Metric::HeaderCacheRead.time(|| fs::read(path)) else {
            Metric::HeaderMissing.add(1);
            return None;
        };
        let saved = Metric::HeaderCheck.time(|| self.validate(bytes, text));
        if saved.is_none() {
            Metric::HeaderInvalid.add(1);
        }
        saved
    }

    fn validate(&self, mut bytes: Vec<u8>, text: &str) -> Option<Saved> {
        let (data, sum) = bytes.split_last_chunk()?;
        // Never trust a path hash or timestamps to identify file contents.
        let payload = data
            .strip_prefix(self.stamp.as_slice())?
            .strip_prefix(&(text.len() as u64).to_le_bytes())?
            .strip_prefix(text.as_bytes())?;
        let start = data.len() - payload.len();
        if checksum(data) != u64::from_le_bytes(*sum) {
            return None;
        }
        bytes.truncate(bytes.len() - 8);
        Some(Saved { bytes, start })
    }

    pub fn save(
        &self,
        inputs: &crate::InputFiles,
        path: &Path,
        text: &str,
        pages: &[OnceLock<Page>],
    ) -> Result<(), String> {
        let mut bytes = Vec::with_capacity(self.stamp.len() + 2 * text.len() + 16);
        bytes.extend_from_slice(&self.stamp);
        bytes.extend((text.len() as u64).to_le_bytes());
        bytes.extend_from_slice(text.as_bytes());

        let mut pos = 0;
        while pos < text.len() {
            // A long logical line can leave intervening pages empty.
            let Some(page) = pages[pos / super::PAGE_BYTES].get() else {
                return Ok(());
            };
            for record in &page.lines {
                let at = bytes.len();
                bytes.extend([0; 4]);
                bytes.extend(record.next_line.to_le_bytes());
                bytes.push(match record.kind {
                    LineKind::If => 0,
                    LineKind::Elif => 1,
                    LineKind::Always => 2,
                    LineKind::Raw => 3,
                    LineKind::Other => 4,
                });
                for t in &page.tokens[record.tokens.clone()] {
                    append(&mut bytes, token_tag(t), record.next_line, t.loc, &t.text);
                }
                // A later build can activate an ill-formed literal or
                // select only the directive prefix preceding it.
                if let Some(e) = &record.error {
                    append(&mut bytes, ERROR, record.next_line, e.loc, &e.msg);
                }
                let Ok(len) = u32::try_from(bytes.len() - at - 4) else {
                    return Ok(());
                };
                bytes[at..at + 4].copy_from_slice(&len.to_le_bytes());
            }
            pos = page.end;
        }
        let sum = checksum(&bytes);
        bytes.extend(sum.to_le_bytes());
        cache::write(inputs, "header", path, &bytes)
    }
}

const ERROR: u8 = 6;
const SPACE: u8 = 128;
const WIDE: u8 = 255;

fn token_tag(t: &Token) -> u8 {
    let kind = match t.kind {
        TokenKind::Ident => 0,
        TokenKind::Number => 1,
        TokenKind::StringLiteral => 2,
        TokenKind::CharLiteral => 3,
        TokenKind::Invalid => 4,
        _ => 5,
    };
    if t.space { kind | SPACE } else { kind }
}

// Most tokens are on the physical line immediately before next_line.
// Keep full positions for long lines, spellings and spliced directives.
fn append(out: &mut Vec<u8>, tag: u8, next_line: u32, loc: Loc, text: &str) {
    let delta = next_line - loc.line;
    if delta < 256 && loc.column < 256 && text.len() < 256 {
        out.extend([tag, delta as u8, loc.column as u8, text.len() as u8]);
    } else {
        out.extend([WIDE, tag]);
        out.extend(loc.line.to_le_bytes());
        out.extend(loc.column.to_le_bytes());
        out.extend((text.len() as u32).to_le_bytes());
    }
    out.extend_from_slice(text.as_bytes());
}

pub(super) struct Saved {
    bytes: Vec<u8>,
    start: usize,
}

impl Saved {
    pub fn next(
        &self,
        cursor: &mut Lines,
        group: Option<&Group>,
        out: &mut Vec<Token>,
    ) -> Result<bool, Failure> {
        let mut rest = &self.bytes[self.start + cursor.pos..];
        while !rest.is_empty() {
            let Some((kind, next, line, tail)) = record(rest) else {
                return Err(invalid(cursor));
            };
            rest = tail;
            cursor.pos = self.bytes.len() - self.start - rest.len();
            cursor.line = next;
            let limit = match kind.select(group) {
                Selection::Skip => continue,
                Selection::Prefix => 2,
                Selection::Full => usize::MAX,
            };
            let mut tokens = line;
            while !tokens.is_empty() && out.len() < limit {
                let Some((token, tail)) = token(tokens, cursor) else {
                    return Err(invalid(cursor));
                };
                out.push(token?);
                tokens = tail;
            }
            return Ok(true);
        }
        Ok(false)
    }
}

fn invalid(cursor: &Lines) -> Failure {
    Failure::at(
        Loc {
            file: cursor.file,
            line: cursor.line,
            column: 1,
        },
        "invalid header cache entry",
    )
}

fn record(bytes: &[u8]) -> Option<(LineKind, u32, &[u8], &[u8])> {
    let (size, bytes) = bytes.split_first_chunk()?;
    let (line, tail) = bytes.split_at_checked(u32::from_le_bytes(*size) as usize)?;
    let (next, line) = line.split_first_chunk()?;
    let (&tag, line) = line.split_first()?;
    use LineKind::*;
    let kind = *[If, Elif, Always, Raw, Other].get(tag as usize)?;
    Some((kind, u32::from_le_bytes(*next), line, tail))
}

fn token<'a>(bytes: &'a [u8], cursor: &Lines) -> Option<(Result<Token, Failure>, &'a [u8])> {
    let (&[tag, delta, col, len], rest) = bytes.split_first_chunk()?;
    let (tag, line, column, len, rest) = if tag == WIDE {
        let (line, rest) = bytes[2..].split_first_chunk()?;
        let (col, rest) = rest.split_first_chunk()?;
        let (len, rest) = rest.split_first_chunk()?;
        (
            bytes[1],
            u32::from_le_bytes(*line),
            u32::from_le_bytes(*col),
            u32::from_le_bytes(*len),
            rest,
        )
    } else {
        (
            tag,
            cursor.line.checked_sub(delta.into())?,
            col.into(),
            len.into(),
            rest,
        )
    };
    let (text, tail) = rest.split_at_checked(len as usize)?;
    let text = std::str::from_utf8(text).ok()?;
    let loc = Loc {
        file: cursor.file,
        line,
        column,
    };
    let kind = match tag & !SPACE {
        0 => TokenKind::Ident,
        1 => TokenKind::Number,
        2 => TokenKind::StringLiteral,
        3 => TokenKind::CharLiteral,
        4 => TokenKind::Invalid,
        5 if !text.is_empty() => punct(text).0,
        ERROR => return Some((Err(Failure::at(loc, text)), tail)),
        _ => return None,
    };
    Some((Ok(Token::new(kind, text, tag & SPACE != 0, loc)), tail))
}
