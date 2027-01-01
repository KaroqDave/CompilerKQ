//! The parser can keep names after consuming the token that declared them.
//! Seal each batch of spellings in an immutable chunk, reusing the token
//! buffer and retaining only offsets for diagnostics.

use super::{Failure, Preprocessor, Spelling};
use crate::diag::Error;
use crate::lexer::{Lexer, Token, TokenKind};
use crate::parser::HeaderTypes;
use crate::stats::Metric;
use std::cell::OnceCell;

// Group short batches so each macro invocation need not allocate storage.
// OnceCell keeps the published bytes immutable while we add later batches.
#[derive(Default)]
struct Spellings {
    next: OnceCell<Box<Page>>,
}

const PAGE_SIZE: usize = 128;

struct Page {
    entries: [OnceCell<Spelling>; PAGE_SIZE],
    tail: Spellings,
}

impl Spellings {
    fn store<'a>(tail: &mut &'a Self, batch: usize, input: &[u8]) -> &'a [u8] {
        let page = tail.next.get_or_init(|| {
            Box::new(Page {
                entries: [const { OnceCell::new() }; PAGE_SIZE],
                tail: Spellings::default(),
            })
        });
        let index = batch % PAGE_SIZE;
        let bytes = page.entries[index]
            .get_or_init(|| {
                Spelling::from(std::str::from_utf8(input).expect("UTF-8 token spellings"))
            })
            .as_bytes();
        if index + 1 == PAGE_SIZE {
            *tail = &page.tail;
        }
        bytes
    }
}

impl Drop for Spellings {
    fn drop(&mut self) {
        let mut next = self.next.take();
        while let Some(mut page) = next {
            next = page.tail.next.take();
        }
    }
}

pub struct Stream<'a> {
    pp: Preprocessor<'a>,
    tail: &'a Spellings,
    chunks: Vec<(u32, &'a [u8])>,
    types: HeaderTypes<'a>,
    pos: usize,
    failure: Option<Failure>,
    history: Option<History>,
}

// A failed incremental comparison may span several refills. Replay through
// the first mismatch without expanding macros or issuing warnings twice.
#[derive(Default)]
struct History {
    encoded: Vec<u8>,
    // Tokens of the current batch that the parser read since this one
    // still need encoding. None while a comparison reads ahead.
    pending: Option<usize>,
    replay: Vec<Token>,
}

// Punctuation and supported keywords have one canonical spelling. For
// the others keep the boundaries as well as the bytes (e.g. + + vs ++).
fn encode(out: &mut Vec<u8>, token: Token, spelling: &[u8]) {
    out.push(token.kind as u8);
    if variable_spelling(token.kind) {
        out.extend(token.len.to_le_bytes());
        out.extend_from_slice(spelling);
    }
}

fn variable_spelling(kind: TokenKind) -> bool {
    use TokenKind::*;
    matches!(
        kind,
        Ident | Number | StringLiteral | CharLiteral | KwOther | Invalid | Redirect
    )
}

impl Preprocessor<'_> {
    pub fn with_tokens<T>(
        self,
        compile: impl FnOnce(Lexer<'_, '_>) -> Result<T, Error>,
    ) -> Result<T, String> {
        let storage = Spellings::default();
        let mut stream = Stream::new(self, &storage);
        let result = compile(Lexer::stream(&mut stream))
            .map_err(|e| stream.pp.render(&e, &stream.chunks))?;
        stream.pp.check_failed()?;
        Ok(result)
    }
}

// Warnings. Offsets stay valid after the tokens themselves are gone.
impl Stream<'_> {
    pub fn checks(&self) -> bool {
        self.pp.checks()
    }

    pub fn warn(&mut self, flag: crate::warnings::Flag, pos: u32, until: Option<u32>, msg: &str) {
        self.pp.warn(flag, pos, until, msg, &self.chunks);
    }

    pub fn hints(&self, start: u32, end: u32) -> Vec<(u32, super::Hint)> {
        self.pp.hints(start, end)
    }

    pub fn in_system_header(&self, pos: u32) -> bool {
        self.pp.in_system_header(pos)
    }

    pub fn in_main_file(&self, pos: u32) -> bool {
        self.pp.in_main_file(pos)
    }
}

// Errors need the spelling of earlier tokens.
impl Stream<'_> {
    pub fn offset(&self, name: &str) -> Option<u32> {
        self.chunks.iter().rev().find_map(|&(base, bytes)| {
            crate::lexer::slice_offset(bytes, name).map(|i| base + i as u32)
        })
    }

    /// Visits the tokens between two positions. Only their brackets and ends
    /// are exact: nothing separates two words in the stream.
    pub fn between(&self, start: u32, pos: u32, visit: &mut dyn FnMut(&[u8], u32)) {
        for &(base, bytes) in &self.chunks {
            let end = bytes.len().min(pos.saturating_sub(base) as usize);
            let bytes = &bytes[..end];
            let mut at = start.saturating_sub(base) as usize;
            while at < end {
                let len = crate::diag::token_len(&bytes[at..]);
                visit(&bytes[at..at + len], base + at as u32);
                at += len;
            }
        }
    }
}

impl<'a> Stream<'a> {
    fn new(pp: Preprocessor<'a>, storage: &'a Spellings) -> Self {
        Self {
            pp,
            tail: storage,
            chunks: Vec::new(),
            types: HeaderTypes::default(),
            pos: 0,
            failure: None,
            history: None,
        }
    }

    #[inline]
    pub fn bytes(&self, token: Token) -> &'a [u8] {
        if token.len == 0 {
            return &[];
        }
        let mut i = self.chunks.len() - 1;
        if self.chunks[i].0 > token.start {
            i = self
                .chunks
                .partition_point(|&(base, _)| base <= token.start)
                - 1;
        }
        let (base, bytes) = self.chunks[i];
        &bytes[(token.start - base) as usize..][..token.len as usize]
    }

    #[inline]
    pub fn read(&mut self, advance: bool) -> Result<Token, Error> {
        let Some(history) = &mut self.history else {
            return self.next(advance);
        };
        let Some(&token) = history.replay.last() else {
            return self.next(advance);
        };
        if advance {
            history.replay.pop();
            let bytes = self.bytes(token);
            encode(&mut self.history.as_mut().unwrap().encoded, token, bytes);
        }
        Ok(token)
    }

    // Encode the tokens that the parser has read, in one go.
    fn encode_pending(&mut self) {
        let Some(history) = &mut self.history else {
            return;
        };
        let Some(start) = history.pending.replace(self.pos) else {
            history.pending = None;
            return;
        };
        let Some(&(base, bytes)) = self.chunks.last() else {
            return;
        };
        for &token in &self.pp.output.tokens[start..self.pos] {
            let spelling = &bytes[(token.start - base) as usize..][..token.len as usize];
            encode(&mut history.encoded, token, spelling);
        }
    }

    fn next(&mut self, advance: bool) -> Result<Token, Error> {
        while self.pos == self.pp.output.tokens.len() {
            Metric::Refill.time(|| self.refill())?;
        }
        let token = self.pp.output.tokens[self.pos];
        if advance && token.kind != TokenKind::Eof {
            self.pos += 1;
        }
        Ok(token)
    }

    pub fn lines(&self, rows: &[(usize, u32)]) -> crate::dwarf::Lines {
        self.pp.lines(rows)
    }

    pub fn record(&mut self) {
        self.history = Some(History {
            pending: Some(self.pos),
            ..History::default()
        });
    }

    pub fn declaration_start(&mut self, token: Token) -> usize {
        self.encode_pending();
        let len = if variable_spelling(token.kind) {
            5 + token.len as usize
        } else {
            1
        };
        self.history.as_ref().unwrap().encoded.len() - len
    }

    pub fn save_tokens(&mut self, out: &mut Vec<u8>) {
        self.encode_pending();
        let history = self.history.as_mut().unwrap();
        debug_assert!(history.replay.is_empty());
        out.extend_from_slice(&history.encoded);
        history.encoded.clear();
    }

    pub fn skip_tokens(&mut self, body: &[u8]) -> Result<bool, Error> {
        self.encode_pending();
        self.history.as_mut().unwrap().pending = None;
        let result = self.compare_tokens(body);
        self.history.as_mut().unwrap().pending = Some(self.pos);
        result
    }

    fn compare_tokens(&mut self, mut body: &[u8]) -> Result<bool, Error> {
        while let Some((&kind, rest)) = body.split_first() {
            let token = self.next(true)?;
            if token.kind != TokenKind::Eof {
                self.history.as_mut().unwrap().replay.push(token);
            }
            if kind != token.kind as u8 {
                break;
            }
            if variable_spelling(token.kind) {
                let Some(tail) = rest
                    .strip_prefix(&token.len.to_le_bytes())
                    .and_then(|bytes| bytes.strip_prefix(self.bytes(token)))
                else {
                    break;
                };
                body = tail;
            } else {
                body = rest;
            }
        }
        let history = self.history.as_mut().unwrap();
        if body.is_empty() {
            history.replay.clear();
            Ok(true)
        } else {
            history.replay.reverse();
            Ok(false)
        }
    }

    pub fn record_alias(&mut self, ty: crate::types::Ty) {
        if let Some(frame) = self.pp.stack.last_mut() {
            if !frame.system
                && matches!(
                    self.pp.files[frame.input.file as usize].contents,
                    super::Contents::Shared(_)
                )
            {
                frame.aliases.push(ty);
            }
        }
    }

    pub fn replay_alias(&self, token: Token) -> Option<(Token, crate::types::Ty)> {
        let out = &self.pp.output;
        let index = self.pos.checked_sub(1)?;
        let ty = *out.aliases.get(index / 4)?;
        if index % 4 != 0 || out.tokens.get(index)?.start != token.start {
            return None;
        }
        Some((*out.tokens.get(index + 2)?, ty))
    }

    fn refill(&mut self) -> Result<(), Error> {
        self.encode_pending();
        self.pp.output.aliases.clear();
        self.pp.output.tokens.clear();
        self.pos = 0;
        if let Some(history) = &mut self.history {
            history.pending = history.pending.and(Some(0));
        }
        // A failure later in a batch must not mask a parser diagnostic on
        // an earlier token. Report it only if the parser asks for more.
        if let Some(e) = self.failure.take() {
            self.pp.output.mark(e.loc);
            return Err(Error::at(self.pp.output.position(), e.msg));
        }
        self.failure = self.pp.fill(false).err();
        let out = &mut self.pp.output;
        if !out.bytes.is_empty() {
            let base = out.base;
            out.base = out.position();
            let bytes = Spellings::store(&mut self.tail, self.chunks.len(), &out.bytes);
            out.bytes.clear();
            self.chunks.push((base, bytes));
            self.pp
                .headers
                .filter(&mut self.types, bytes, base, &mut out.tokens);
            if let Some(trace) = &self.pp.macros.trace {
                let mut trace = trace.borrow_mut();
                for &token in &out.tokens {
                    let i = out
                        .locations
                        .partition_point(|&(start, _)| start <= token.start);
                    let (start, mut loc) = out.locations[i - 1];
                    loc.column += token.start - start;
                    trace.word(
                        token,
                        &bytes[(token.start - base) as usize..][..token.len as usize],
                        Some(loc),
                    );
                }
            }
        }
        Ok(())
    }
}
