//! Share only the results of scanning physical input. Each inclusion still
//! has its own file number, conditional stack, macro expansion and #line map.

mod replay;
pub(super) use replay::Recorder;

use super::tokens::{LineKind, Lines, Selection};
use super::validation::{Digest, Stamp, digest};
use super::{Failure, Group, Loc, Token};
use crate::hash::HashMap;
use crate::stats::Metric;
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

type Entry = OnceLock<Result<Arc<Header>, String>>;

#[derive(Default)]
pub struct Cache {
    entries: Mutex<HashMap<PathBuf, Arc<Entry>>>,
}

pub(super) struct Text {
    pub text: String,
    pub stamp: Stamp,
    digest: OnceLock<Digest>,
}

impl Text {
    pub fn new(text: String, stamp: Stamp) -> Self {
        Self {
            text,
            stamp,
            digest: OnceLock::new(),
        }
    }

    // Translation units sharing a header need its digest only once.
    pub fn digest(&self) -> Digest {
        *self.digest.get_or_init(|| digest(self.text.as_bytes()))
    }
}

pub(super) enum Contents {
    Local(Rc<Text>),
    Shared(Arc<Header>),
}

/// The whole file, normally in one call. The size comes from metadata that
/// the caller needed anyway. A short read of a regular file ends at its end,
/// and the extra byte shows that the file did not grow.
pub fn contents(mut file: fs::File, size: u64) -> io::Result<Vec<u8>> {
    let size = size.min(1 << 30) as usize;
    let mut bytes = vec![0; size + 1];
    let len = file.read(&mut bytes)?;
    bytes.truncate(len);
    if len != size || size == 0 {
        file.read_to_end(&mut bytes)?;
    }
    Ok(bytes)
}

fn read(path: &Path, options: &super::Options) -> Result<Text, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let info = file.metadata().map_err(|e| e.to_string())?;
    options
        .inputs
        .lock()
        .unwrap()
        .insert((info.dev(), info.ino()));
    let stamp = Stamp::trusted(&file, &info, options);
    let text = contents(file, info.len())
        .and_then(|bytes| {
            String::from_utf8(bytes)
                .map_err(|_| io::Error::other("stream did not contain valid UTF-8"))
        })
        .map_err(|e| e.to_string())?;
    Metric::Headers.add(1);
    Metric::HeaderBytes.add(text.len());
    Ok(Text::new(text, stamp))
}

impl Contents {
    pub fn read(
        path: &Path,
        options: &super::Options,
        local: &mut HashMap<PathBuf, Rc<Text>>,
        validation: Option<&super::Validation>,
    ) -> Result<Self, String> {
        let load = || {
            if let Some(text) = validation.and_then(|v| v.prior_read(path, options)) {
                return Ok(text);
            }
            read(path, options)
        };
        let Some(cache) = &options.cache else {
            // Only reuse the text. An unguarded header can select different
            // branches or remap its line numbers on each inclusion.
            if let Some(text) = local.get(path) {
                Metric::HeaderHits.add(1);
                return Ok(Self::Local(text.clone()));
            }
            let text = Rc::new(load()?);
            local.insert(path.to_owned(), text.clone());
            return Ok(Self::Local(text));
        };
        // Release the table lock before doing I/O. Unrelated headers can
        // load concurrently and nested includes never hold a cache lock.
        let entry = {
            let mut entries = cache.entries.lock().unwrap();
            if let Some(entry) = entries.get(path) {
                Metric::HeaderHits.add(1);
                entry.clone()
            } else {
                let entry = Arc::new(Entry::new());
                entries.insert(path.to_owned(), entry.clone());
                entry
            }
        };
        entry
            .get_or_init(|| Ok(Arc::new(Header::new(load()?))))
            .clone()
            .map(Self::Shared)
    }

    pub fn text(&self) -> &str {
        &self.source().text
    }

    pub fn source(&self) -> &Text {
        match self {
            Self::Local(text) => text,
            Self::Shared(header) => &header.text,
        }
    }
}

// Fill one page on demand. A logical line belongs to the page where it
// starts, even if a splice or a long line carries it across several pages.
const PAGE_BYTES: usize = 4096;

pub(super) struct Header {
    text: Text,
    pages: Vec<OnceLock<Page>>,
    replay: OnceLock<Option<replay::Replay>>,
}

impl Header {
    fn new(text: Text) -> Self {
        let mut pages = Vec::new();
        pages.resize_with(text.text.len().div_ceil(PAGE_BYTES), OnceLock::new);
        Self {
            text,
            pages,
            replay: OnceLock::new(),
        }
    }
}

struct Page {
    tokens: Box<[Token]>,
    lines: Box<[Record]>,
    end: usize,
    next_line: u32,
    block: Option<Loc>,
}

struct Record {
    tokens: std::ops::Range<usize>,
    next_line: u32,
    kind: LineKind,
    error: Option<Box<Failure>>,
}

impl Page {
    fn scan(header: &Header, cursor: &Lines) -> Self {
        let mut scanner = Lines::new(0, cursor.trigraphs);
        scanner.pos = cursor.pos;
        scanner.line = cursor.line;
        scanner.block = cursor.block;
        let limit = ((scanner.pos / PAGE_BYTES + 1) * PAGE_BYTES).min(header.text.text.len());
        let mut tokens = Vec::new();
        let mut lines = Vec::new();
        while scanner.pos < limit {
            let start = tokens.len();
            let line = scanner.read(&header.text.text);
            let kind = line.kind;
            // Another translation unit can select text we skip, or skip a
            // malformed literal that would be an error in an active group.
            let error = line.scan(Selection::Full, &mut tokens).err().map(Box::new);
            if tokens.len() != start || error.is_some() {
                lines.push(Record {
                    tokens: start..tokens.len(),
                    next_line: scanner.line,
                    kind,
                    error,
                });
            }
        }
        Metric::Tokens.add(tokens.len());
        Self {
            tokens: tokens.into_boxed_slice(),
            lines: lines.into_boxed_slice(),
            end: scanner.pos,
            next_line: scanner.line,
            block: scanner.block,
        }
    }
}

// A position between two logical lines of a shared header.
#[derive(Clone, Copy, Default)]
pub(super) struct Mark {
    pos: usize,
    line: u32,
    block: Option<Loc>,
    index: usize,
}

pub(super) struct Reader {
    lines: Lines,
    index: usize,
}

impl Reader {
    pub fn new(file: u32, trigraphs: bool) -> Self {
        Self {
            lines: Lines::new(file, trigraphs),
            index: 0,
        }
    }

    pub fn line(&self) -> u32 {
        self.lines.line
    }

    pub fn mark(&self) -> Mark {
        Mark {
            pos: self.lines.pos,
            line: self.lines.line,
            block: self.lines.block,
            index: self.index,
        }
    }

    fn resume(&mut self, mark: &Mark) {
        self.lines.pos = mark.pos;
        self.lines.line = mark.line;
        self.lines.block = mark.block;
        self.index = mark.index;
    }

    pub fn next(
        &mut self,
        contents: &Contents,
        group: Option<&Group>,
        out: &mut Vec<Token>,
    ) -> Result<bool, Failure> {
        out.clear();
        let cursor = &mut self.lines;
        let Contents::Shared(header) = contents else {
            while cursor.pos < contents.text().len() {
                let line = cursor.read(contents.text());
                line.scan(line.kind.select(group), out)?;
                if !out.is_empty() {
                    Metric::Tokens.add(out.len());
                    return Ok(true);
                }
            }
            return self.end();
        };
        while cursor.pos < header.text.text.len() {
            let page =
                header.pages[cursor.pos / PAGE_BYTES].get_or_init(|| Page::scan(header, cursor));
            while let Some(record) = page.lines.get(self.index) {
                self.index += 1;
                cursor.line = record.next_line;
                let tokens = &page.tokens[record.tokens.clone()];
                let selected = match record.kind.select(group) {
                    Selection::Skip => continue,
                    Selection::Prefix => &tokens[..2],
                    Selection::Full => {
                        if let Some(e) = &record.error {
                            let mut loc = e.loc;
                            loc.file = cursor.file;
                            return Err(Failure::at(loc, &e.msg));
                        }
                        tokens
                    }
                };
                out.extend(selected.iter().cloned().map(|mut t| {
                    t.loc.file = cursor.file;
                    t
                }));
                return Ok(true);
            }
            cursor.pos = page.end;
            cursor.line = page.next_line;
            cursor.block = page.block;
            self.index = 0;
        }
        self.end()
    }

    fn end(&self) -> Result<bool, Failure> {
        let cursor = &self.lines;
        if let Some(mut loc) = cursor.block {
            loc.file = cursor.file;
            return Err(Failure::at(loc, "unterminated comment"));
        }
        Ok(false)
    }
}

#[test]
fn files_are_read_in_full_whatever_size_was_expected() {
    let path = std::env::temp_dir().join(format!("kqcc-contents-{}", std::process::id()));
    for len in [0, 1, 7, 8, 5000] {
        let text = vec![b'x'; len];
        fs::write(&path, &text).unwrap();
        for size in [0, 1, 7, 8, 9, 6000] {
            let file = fs::File::open(&path).unwrap();
            assert_eq!(contents(file, size).unwrap(), text, "{len} {size}");
        }
    }
    fs::remove_file(path).unwrap();
}
