//! Share only the results of scanning physical input. Each inclusion still
//! has its own file number, conditional stack, macro expansion and #line map.

mod disk;
mod replay;

use super::tokens::{LineKind, Lines, Selection};
use super::{Failure, Group, Loc, Token};
use crate::stats::Metric;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

type Entry = OnceLock<Result<Arc<Header>, String>>;

pub struct Cache {
    entries: Mutex<HashMap<PathBuf, Arc<Entry>>>,
    shared: bool,
    disk: Option<disk::Store>,
}

impl Cache {
    pub fn new(shared: bool, dir: Option<&Path>) -> Self {
        Self {
            entries: Mutex::default(),
            shared,
            disk: dir.and_then(disk::Store::new),
        }
    }

    pub fn save(&self, inputs: &crate::InputFiles) -> Result<(), String> {
        let Some(store) = &self.disk else {
            return Ok(());
        };
        let _timer = Metric::HeaderWrite.start();
        for entry in self.entries.lock().unwrap().values() {
            let Some(Ok(header)) = entry.get() else {
                continue;
            };
            if let Tape::Pages {
                pages,
                pending: Some(path),
            } = &header.tape
            {
                store.save(inputs, path, &header.text, pages)?;
            }
        }
        Ok(())
    }
}

pub(super) enum Contents {
    Local(Rc<String>),
    Shared(Arc<Header>),
}

fn read(path: &Path, options: &super::Options) -> Result<String, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let info = file.metadata().map_err(|e| e.to_string())?;
    options
        .inputs
        .lock()
        .unwrap()
        .insert((info.dev(), info.ino()));
    // Use the size already read for input protection. The extra byte
    // permits the EOF probe without another allocation or metadata call.
    let mut text = String::with_capacity(info.len().min(16 << 20) as usize + 1);
    file.take(u64::MAX)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    Metric::Headers.add(1);
    Metric::HeaderBytes.add(text.len());
    Ok(text)
}

impl Contents {
    pub fn read(
        path: &Path,
        system: bool,
        options: &super::Options,
        local: &mut HashMap<PathBuf, Rc<String>>,
        validation: Option<&super::Validation>,
    ) -> Result<Self, String> {
        let load = || {
            if let Some(text) = validation.and_then(|v| v.prior_read(path, options)) {
                return Ok(text);
            }
            read(path, options)
        };
        let Some(cache) = options.cache.as_ref().filter(|c| c.shared || system) else {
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
            .get_or_init(|| {
                let text = load()?;
                let store = cache.disk.as_ref().filter(|_| system);
                Ok(Arc::new(Header::new(text, path, store)))
            })
            .clone()
            .map(Self::Shared)
    }

    pub fn text(&self) -> &str {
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
    text: String,
    tape: Tape,
    replay: OnceLock<Option<replay::Replay>>,
}

enum Tape {
    Pages {
        pages: Vec<OnceLock<Page>>,
        pending: Option<PathBuf>,
    },
    Saved(disk::Saved),
}

impl Header {
    fn new(text: String, path: &Path, store: Option<&disk::Store>) -> Self {
        let pending = if let Some(store) = store {
            let path = store.path(path);
            if let Some(saved) = store.load(&path, &text) {
                Metric::PersistentHits.add(1);
                return Self {
                    text,
                    tape: Tape::Saved(saved),
                    replay: OnceLock::new(),
                };
            }
            Some(path)
        } else {
            None
        };
        let mut pages = Vec::new();
        pages.resize_with(text.len().div_ceil(PAGE_BYTES), OnceLock::new);
        Self {
            text,
            tape: Tape::Pages { pages, pending },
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
        let mut scanner = Lines::new(0);
        scanner.pos = cursor.pos;
        scanner.line = cursor.line;
        scanner.block = cursor.block;
        let limit = ((scanner.pos / PAGE_BYTES + 1) * PAGE_BYTES).min(header.text.len());
        let mut tokens = Vec::new();
        let mut lines = Vec::new();
        while scanner.pos < limit {
            let start = tokens.len();
            let line = scanner.read(&header.text);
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

pub(super) struct Reader {
    lines: Lines,
    index: usize,
}

impl Reader {
    pub fn new(file: u32) -> Self {
        Self {
            lines: Lines::new(file),
            index: 0,
        }
    }

    pub fn line(&self) -> u32 {
        self.lines.line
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
        let pages = match &header.tape {
            Tape::Saved(saved) => return saved.next(cursor, group, out),
            Tape::Pages { pages, .. } => pages,
        };
        while cursor.pos < header.text.len() {
            let page = pages[cursor.pos / PAGE_BYTES].get_or_init(|| Page::scan(header, cursor));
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
fn persisted_lines_track_edits_and_deferred_errors() {
    use super::{Options, Preprocessor};

    let dir = std::env::temp_dir().join(format!("kqcc-{}-headers", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("value.h");
    let long = "a".repeat(300);
    let header = format!(
        "#define LONG /*{}*/ \"{long}\"\n#if 0\n#if \"unused\n#endif\n#endif\n{}",
        "comment\n".repeat(1200),
        include_str!("../../tests/errors/pp_tape.h")
    );
    fs::write(&path, &header).unwrap();
    let build = |prefix: &str, hit: bool| {
        let options = Options {
            cache: Some(Cache::new(false, Some(&dir))),
            ..Options::default()
        };
        let mut warnings = Vec::new();
        let source = format!("{prefix}#include \"value.h\"\nVALUE LONG\n");
        let parent = dir.join("parent.h");
        let mut pp = Preprocessor::new(
            parent.to_str().unwrap(),
            source.into_bytes(),
            &options,
            &mut warnings,
        )
        .unwrap();
        // Quoted children inherit system status from their parent.
        pp.stack[0].system = true;
        let result = pp.text();
        let cache = options.cache.as_ref().unwrap();
        {
            let entries = cache.entries.lock().unwrap();
            let header = entries[&path].get().unwrap().as_ref().unwrap();
            assert_eq!(matches!(header.tape, Tape::Saved(_)), hit);
        }
        if result.is_ok() {
            cache.save(&options.inputs.into_inner().unwrap()).unwrap();
        }
        result
    };
    assert_eq!(
        build("", false).unwrap(),
        format!("42 \"{long}\"\n").as_bytes()
    );
    assert_eq!(
        build("", true).unwrap(),
        format!("42 \"{long}\"\n").as_bytes()
    );
    let error = build("#define BROKEN\n", true).unwrap_err();
    assert!(
        error.contains("broken.h:501:5: error: unterminated string literal"),
        "{error}"
    );

    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    fs::write(&path, header.replace("42", "37")).unwrap();
    fs::File::open(&path).unwrap().set_modified(mtime).unwrap();
    assert_eq!(
        build("", false).unwrap(),
        format!("37 \"{long}\"\n").as_bytes()
    );
    assert_eq!(
        build("", true).unwrap(),
        format!("37 \"{long}\"\n").as_bytes()
    );
    fs::remove_dir_all(dir).unwrap();
}
