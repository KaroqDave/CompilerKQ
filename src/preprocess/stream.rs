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
}

impl Preprocessor<'_> {
    pub fn with_tokens<T>(
        self,
        compile: impl FnOnce(Lexer<'_, '_>) -> Result<T, Error>,
    ) -> Result<T, String> {
        let storage = Spellings::default();
        let mut stream = Stream::new(self, &storage);
        compile(Lexer::stream(&mut stream)).map_err(|e| stream.pp.render(&e))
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
        while self.pos == self.pp.output.tokens.len() {
            Metric::Refill.time(|| self.refill())?;
        }
        let token = self.pp.output.tokens[self.pos];
        if advance && token.kind != TokenKind::Eof {
            self.pos += 1;
        }
        Ok(token)
    }

    fn refill(&mut self) -> Result<(), Error> {
        self.pp.output.tokens.clear();
        self.pos = 0;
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
        }
        Ok(())
    }
}
