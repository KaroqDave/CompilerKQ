//! Preprocess one translation unit, sharing macro definitions across includes
//! but keeping conditional groups and physical source positions file-local.

mod condition;
mod headers;
mod macros;
mod report;
mod stream;
mod tape;
mod tokens;
mod validation;
mod warn;
pub use validation::{Validation, recorded_source};

pub use stream::Stream;
pub use tape::{Cache, contents};
pub use warn::{Format, Hint};

use crate::diag::{Error, Loc};
use crate::hash::{HashMap, HashSet};
use crate::lexer::{self, TokenKind};
use crate::stats::Metric;
use crate::warnings::Flag;
use macros::Macros;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};
use tape::{Contents, Reader, Recorder, Text};
use tokens::{Spelling, is_ident, tokenize};
use validation::Stamp;

#[derive(Default)]
pub struct Options {
    // The search order: quoted names only, all names, then -isystem before
    // and -idirafter behind the installed headers.
    pub quoted: Vec<PathBuf>,
    pub includes: Vec<PathBuf>,
    pub system: Vec<PathBuf>,
    pub after: Vec<PathBuf>,
    pub no_standard_includes: bool,
    /// Headers to include before the source.
    pub forced: Vec<String>,
    pub no_trigraphs: bool,
    /// One of the gnu language modes.
    pub gnu: bool,
    pub definitions: Vec<(bool, String)>,
    /// Write line information, which depends on where the source is.
    pub debug: bool,
    pub cache: Option<Cache>,
    // Whether each device holds a local filesystem.
    devices: std::sync::Mutex<HashMap<u64, bool>>,
    pub inputs: std::sync::Mutex<crate::InputFiles>,
    /// The headers of each source, if dependencies were asked for.
    pub dependencies: Option<std::sync::Mutex<HashMap<String, Vec<PathBuf>>>>,
    pub system_dependencies: bool,
    pub warnings: crate::warnings::Options,
}

impl Options {
    pub fn add_dependencies(&self, source: &str, headers: impl IntoIterator<Item = PathBuf>) {
        if let Some(map) = &self.dependencies {
            let mut map = map.lock().unwrap();
            if let Some(list) = map.get_mut(source) {
                list.extend(headers);
            } else {
                map.insert(source.to_owned(), headers.into_iter().collect());
            }
        }
    }
}

// Where an include search found a header. Only the installed headers need
// the filter for declarations, but dependencies omit both system kinds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    User,
    System,
    Installed,
}

#[derive(Clone)]
struct Found {
    path: PathBuf,
    origin: Origin,
    // Where #include_next continues in the list of directories: after the
    // one that led to this header, and at the start for a header next to
    // the one including it. Absolute names have no such place.
    next: Option<usize>,
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokenKind,
    text: Spelling,
    space: bool,
    loc: Loc,
}
impl Token {
    fn new(kind: TokenKind, text: impl Into<Spelling>, space: bool, loc: Loc) -> Self {
        Self {
            kind,
            text: text.into(),
            space,
            loc,
        }
    }
}

#[derive(Debug)]
struct Failure {
    loc: Loc,
    msg: String,
}
impl Failure {
    fn at(loc: Loc, msg: impl Into<String>) -> Self {
        Self {
            loc,
            msg: msg.into(),
        }
    }
}

struct Builtins<'a> {
    validation: Option<&'a Validation>,
    // Where the next token goes, and whether a system header is open.
    position: u32,
    system: bool,
    file: &'a str,
    line_delta: i64,
    date: &'a str,
    time: &'a str,
}

struct Source {
    name: String,
    system: bool,
    contents: Contents,
    // Where each line starts, once a message has to show one.
    lines: std::cell::OnceCell<Vec<u32>>,
    // First physical line affected, replacement line number and filename.
    remaps: Vec<(u32, u32, String)>,
}

#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    base: u32,
    tokens: Vec<lexer::Token>,
    aliases: Vec<crate::types::Ty>,
    locations: Vec<(u32, Loc)>,
    last_line: Option<u32>,
    packed: bool,
}

/// Follows the keyword of each record while `#pragma pack(1)` is active. No
/// source token has this spelling, and it can only affect a definition.
pub const PACKED: &[u8] = b"#pragma pack";

impl Output {
    fn position(&self) -> u32 {
        self.base + self.bytes.len() as u32
    }

    // Adjacent spellings with adjacent source columns need only one
    // mapping. Saved parser offsets can outlive the current token batch.
    fn mark(&mut self, loc: Loc) {
        let start = self.position();
        if let Some(&(prev, origin)) = self.locations.last() {
            if origin.file == loc.file
                && origin.line == loc.line
                && origin.column.checked_add(start - prev) == Some(loc.column)
            {
                return;
            }
        }
        self.locations.push((start, loc));
    }

    #[inline]
    fn emit(&mut self, token: &Token, raw: bool) -> Result<(), Failure> {
        let loc = token.loc;
        let bytes = token.text.as_bytes();
        if self.position() as usize + bytes.len() + 2 >= u32::MAX as usize {
            return Err(Failure::at(loc, "preprocessed file is too large"));
        }
        let spelling: &[u8] = match bytes {
            b"<:" => b"[",
            b":>" => b"]",
            b"<%" => b"{",
            b"%>" => b"}",
            text => text,
        };
        if raw {
            // Arguments of a macro can be on later lines than its other
            // tokens. Going back to those does not start a line.
            let last = self.last_line.unwrap_or(loc.line);
            if self.last_line.is_some() {
                self.bytes.push(if loc.line > last { b'\n' } else { b' ' });
            }
            self.last_line = Some(last.max(loc.line));
        } else {
            self.mark(loc);
            // Keywords remain eligible macro names until expansion ends.
            let kind = if token.kind == TokenKind::Ident {
                lexer::word_kind(spelling)
            } else {
                token.kind
            };
            self.tokens.push(lexer::Token {
                kind,
                start: self.position(),
                len: spelling.len() as u32,
            });
            if self.packed && matches!(kind, TokenKind::KwStruct | TokenKind::KwUnion) {
                self.bytes.extend_from_slice(spelling);
                self.tokens.push(lexer::Token {
                    kind: TokenKind::KwOther,
                    start: self.position(),
                    len: PACKED.len() as u32,
                });
                self.bytes.extend_from_slice(PACKED);
                return Ok(());
            }
        }
        self.bytes.extend_from_slice(spelling);
        Ok(())
    }
}

impl Preprocessor<'_> {
    // The file and line that a source position claims to be at.
    fn presumed(&self, loc: Loc) -> (&str, u32) {
        let src = &self.files[loc.file as usize];
        // Line tables ask for every statement, and generated files can have
        // a directive for each.
        match src.remaps.partition_point(|r| r.0 <= loc.line) {
            0 => (&src.name, loc.line),
            i => {
                let (start, number, name) = &src.remaps[i - 1];
                (name, number + (loc.line - start))
            }
        }
    }

    fn lines(&self, rows: &[(usize, u32)]) -> crate::dwarf::Lines {
        let mut lines = crate::dwarf::Lines::new(&self.files[0].name);
        let origins = &self.output.locations;
        for &(code, pos) in rows {
            let i = origins.partition_point(|&(start, _)| start <= pos);
            let (file, line) = self.presumed(origins[i - 1].1);
            lines.push(code, file, line);
        }
        lines
    }

    /// Marks `len` bytes, or the token at the position.
    fn diagnostic(&self, loc: Loc, len: Option<usize>, kind: &str, msg: &str) -> String {
        let (file, line) = self.presumed(loc);
        Error::at_line(
            file,
            line as usize,
            self.line(loc).as_bytes(),
            loc.column as usize - 1,
            len,
            kind,
            msg,
        )
    }

    fn line(&self, loc: Loc) -> &str {
        let source = &self.files[loc.file as usize];
        let text = source.contents.text();
        let lines = source.lines.get_or_init(|| {
            let ends = text.bytes().enumerate().filter(|&(_, b)| b == b'\n');
            std::iter::once(0)
                .chain(ends.map(|(i, _)| i as u32 + 1))
                .collect()
        });
        let Some(&start) = lines.get(loc.line as usize - 1) else {
            return "";
        };
        let end = lines.get(loc.line as usize);
        &text[start as usize..end.map_or(text.len(), |&end| end as usize - 1)]
    }

    fn locate(&self, pos: u32) -> Option<Loc> {
        let origins = &self.output.locations;
        let i = origins.partition_point(|&(start, _)| start <= pos);
        let (start, mut loc) = origins[i.checked_sub(1)?];
        loc.column = loc.column.saturating_add(pos - start);
        Some(loc)
    }
}

#[derive(Clone)]
struct Group {
    parent: bool,
    taken: bool,
    active: bool,
    seen_else: bool,
    loc: Loc,
}

// Only commit a guard after seeing the entire file. A second outer
// branch or any tokens outside the group can matter on the next include.
#[derive(Clone, Default)]
enum Guard {
    Start,
    Ifndef(Spelling),
    Defined(Spelling),
    Closed(Spelling),
    #[default]
    None,
}

impl Guard {
    fn observe(&mut self, line: &[Token], depth: usize, is_directive: bool) {
        use Guard::*;
        let directive = match line {
            [_, name, ..] if is_directive => name.text.as_bytes(),
            _ => b"",
        };
        match self {
            Start if directive == b"ifndef" && line.len() == 3 => {
                *self = Ifndef(line[2].text.clone());
            }
            Ifndef(name)
                if directive == b"define" && line.get(2).is_some_and(|t| t.text == *name) =>
            {
                *self = Defined(name.clone());
            }
            Defined(_) if depth > 1 => {}
            Defined(name) if directive == b"endif" => *self = Closed(name.clone()),
            Defined(_) if !matches!(directive, b"else" | b"elif") => {}
            _ => *self = None,
        }
    }
}

struct Frame {
    aliases: Vec<crate::types::Ty>,
    path: PathBuf,
    filename: String,
    delta: i64,
    origin: Origin,
    // See Found.
    next: Option<usize>,
    system: bool,
    input: FileInput,
}

impl Frame {
    /// The file and line that a directive claims to be at.
    fn place(&self, loc: Loc) -> String {
        format!("{}:{}", self.filename, i64::from(loc.line) + self.delta)
    }
}

struct FileInput {
    file: u32,
    lines: Reader,
    guard: Guard,
    groups: Vec<Group>,
    line: Vec<Token>,
    boundary: bool,
    system: bool,
    recorder: Option<Box<Recorder>>,
}

impl FileInput {
    // A directive ends the current rescan. Leave it for the driver so it
    // cannot change the macro environment underneath a pending replacement.
    #[inline(always)]
    fn next(&mut self, source: &Source, macros: &Macros) -> Result<Option<Token>, Failure> {
        if self.boundary {
            return Ok(None);
        }
        if self.line.is_empty() {
            self.scan(source, macros)?;
        }
        Ok(if self.boundary { None } else { self.line.pop() })
    }

    fn scan(&mut self, source: &Source, macros: &Macros) -> Result<(), Failure> {
        while self.line.is_empty() {
            if let Some(recorder) = &mut self.recorder {
                recorder.mark = self.lines.mark();
                recorder.guard = self.guard.clone();
            }
            if !Metric::Tokenize.time(|| {
                self.lines
                    .next(&source.contents, self.groups.last(), &mut self.line)
            })? {
                self.boundary = true;
                return Ok(());
            }
            if self.line.is_empty() {
                continue;
            }
            let directive = matches!(self.line[0].text.as_bytes(), b"#" | b"%:");
            if !matches!(self.guard, Guard::None) {
                self.guard.observe(&self.line, self.groups.len(), directive);
            }
            if directive {
                self.boundary = true;
                return Ok(());
            }
            if let Some(recorder) = &mut self.recorder {
                if !recorder.tokens(&self.line, macros, self.system) {
                    self.stop_recording(source, &[]);
                }
            }
            self.line[0].space = true;
            self.line.reverse();
        }
        Ok(())
    }

    // Publish what came before the current line.
    fn stop_recording(&mut self, source: &Source, aliases: &[crate::types::Ty]) {
        if let Some(recorder) = self.recorder.take() {
            recorder.finish(&source.contents, Some(&self.groups), aliases);
        }
    }
}

pub struct Preprocessor<'a> {
    pub validation: Option<&'a Validation>,
    options: &'a Options,
    settings: crate::warnings::Settings,
    // Whether a warning was reported as an error.
    failed: bool,
    warnings: &'a mut Vec<String>,
    output: Output,
    files: Vec<Source>,
    stack: Vec<Frame>,
    rescan: macros::Rescan,
    macros: Macros,
    once: HashSet<PathBuf>,
    packs: Vec<bool>,
    guards: HashMap<PathBuf, Spelling>,
    local_headers: HashMap<PathBuf, Rc<Text>>,
    found_headers: std::cell::RefCell<HashMap<String, Found>>,
    // Where the sources define the macros that messages mentioned.
    macro_places: std::cell::RefCell<HashMap<String, report::Places>>,
    // Whether an include directory has a folder such as sys or bits.
    folders: std::cell::RefCell<HashMap<PathBuf, bool>>,
    headers: headers::Declarations,
    date: String,
    time: String,
}

// UTC, once per translation unit. Months and days use the spelling mandated
// by C rather than the process locale.
fn timestamp() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut days = secs / 86400;
    let mut year = 1970;
    let leap = |y: u64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let mut month = 0;
    for n in [
        31,
        28 + u64::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ] {
        if days < n {
            break;
        }
        days -= n;
        month += 1;
    }
    let name = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][month];
    (
        format!("{name} {:2} {year}", days + 1),
        format!(
            "{:02}:{:02}:{:02}",
            (secs / 3600) % 24,
            (secs / 60) % 60,
            secs % 60
        ),
    )
}

pub fn needed(src: &[u8], options: &Options) -> bool {
    !options.definitions.is_empty()
        || !options.forced.is_empty()
        // Only expanded tokens know which file they came from.
        || options.warnings.settings().parser()
        || crate::scan::needs_preprocessing(src)
}

impl<'a> Preprocessor<'a> {
    pub fn trace(&mut self, trace: Option<crate::ripple::Trace>) {
        self.macros.trace = trace;
    }

    pub fn new(
        path: &str,
        src: Vec<u8>,
        options: &'a Options,
        warnings: &'a mut Vec<String>,
    ) -> Result<Self, String> {
        let text = String::from_utf8(src).map_err(|e| {
            Error::at(
                e.utf8_error().valid_up_to() as u32,
                "invalid UTF-8 in preprocessor input",
            )
            .render(path, e.as_bytes())
        })?;
        let (date, time) = timestamp();
        let mut pp = Self {
            validation: None,
            options,
            settings: options.warnings.settings(),
            failed: false,
            warnings,
            output: Output::default(),
            files: Vec::new(),
            stack: Vec::new(),
            rescan: macros::Rescan::default(),
            macros: Macros::new(options.gnu),
            once: HashSet::default(),
            packs: Vec::new(),
            guards: HashMap::default(),
            local_headers: HashMap::default(),
            macro_places: Default::default(),
            found_headers: Default::default(),
            folders: Default::default(),
            headers: headers::Declarations::default(),
            date,
            time,
        };
        if pp.checks() {
            pp.macros.take_notes();
        }
        pp.setup(Loc {
            file: 0,
            line: 1,
            column: 1,
        })
        .map_err(|e| format!("kqcc: error: {}\n", e.msg))?;
        let main = pp.open(
            PathBuf::from(path),
            Contents::Local(Rc::new(Text::new(text, Stamp::NONE))),
            Origin::User,
        );
        pp.stack.push(main);
        Ok(pp)
    }

    /// Process the -include headers before the source. Like gcc, search for
    /// them from the working directory instead of the source's own.
    pub fn include_forced(&mut self) {
        if self.options.forced.is_empty() {
            return;
        }
        let mut text = String::new();
        for name in &self.options.forced {
            text.push_str(&format!("#include \"{name}\"\n"));
        }
        let contents = Contents::Local(Rc::new(Text::new(text, Stamp::NONE)));
        let frame = self.frame("<command-line>".into(), contents, Origin::User);
        self.stack.push(frame);
    }

    pub fn text(mut self) -> Result<Vec<u8>, String> {
        self.fill(true).map_err(|e| self.failure(e.loc, &e.msg))?;
        self.check_failed()?;
        Ok(self.output.bytes)
    }

    fn check_failed(&self) -> Result<(), String> {
        if self.failed {
            return Err("kqcc: error: some warnings are treated as errors".into());
        }
        Ok(())
    }

    fn setup(&mut self, loc: Loc) -> Result<(), Failure> {
        for def in [
            "__STDC__ 1",
            "__STDC_VERSION__ 201112L",
            "__STDC_HOSTED__ 1",
            "__STRICT_ANSI__ 1",
            "__linux__ 1",
            "__linux 1",
            "__unix__ 1",
            "__x86_64__ 1",
            "__amd64__ 1",
            "__LP64__ 1",
            "_LP64 1",
            "__KQCC__ 1",
            // The parser only sees attributes that have to change something.
            "__attribute__(ignored)",
            // Match glibc before BusyBox installs its empty fallback.
            "__restrict restrict",
            // Let glibc declare the C prototype and the ELF name separately.
            // Its fallback macros substitute a different prototype as well.
            "__REDIRECT(name, proto, alias) name proto __asm__ (#alias)",
            "__REDIRECT_NTH __REDIRECT",
            "__REDIRECT_NTHNL __REDIRECT",
            // Undefined, all three would be zero and compare equal.
            "__BYTE_ORDER__ 1234",
            "__ORDER_LITTLE_ENDIAN__ 1234",
            "__ORDER_BIG_ENDIAN__ 4321",
            "__SIZEOF_POINTER__ 8",
            "__SIZEOF_INT__ 4",
            "__SIZEOF_LONG__ 8",
            "__SIZEOF_LONG_LONG__ 8",
            "__SIZEOF_SHORT__ 2",
            "__SIZEOF_FLOAT__ 4",
            "__SIZEOF_DOUBLE__ 8",
            "__SIZEOF_LONG_DOUBLE__ 16",
            "__LDBL_MANT_DIG__ 64",
            "__LDBL_DIG__ 18",
            "__LDBL_DECIMAL_DIG__ 21",
            "__LDBL_MIN_EXP__ (-16381)",
            "__LDBL_MAX_EXP__ 16384",
            "__LDBL_MIN_10_EXP__ (-4931)",
            "__LDBL_MAX_10_EXP__ 4932",
            "__LDBL_MAX__ 0x1.fffffffffffffffep16383L",
            "__LDBL_MIN__ 0x1p-16382L",
            "__LDBL_EPSILON__ 0x1p-63L",
            "__LDBL_HAS_DENORM__ 1",
            "__LDBL_DENORM_MIN__ 0x1p-16445L",
            "__CHAR_BIT__ 8",
            "__FLT_RADIX__ 2",
            "__FLT_MANT_DIG__ 24",
            "__DBL_MANT_DIG__ 53",
            "__FLT_DIG__ 6",
            "__DBL_DIG__ 15",
            "__FLT_MAX_EXP__ 128",
            "__DBL_MAX_EXP__ 1024",
            "__FLT_MAX_10_EXP__ 38",
            "__DBL_MAX_10_EXP__ 308",
            "__FLT_MIN_10_EXP__ (-37)",
            "__DBL_MIN_10_EXP__ (-307)",
            "__FLT_MIN_EXP__ (-125)",
            "__DBL_MIN_EXP__ (-1021)",
            "__FLT_MAX__ 0x1.fffffep127F",
            "__DBL_MAX__ 0x1.fffffffffffffp1023",
            "__FLT_MIN__ 0x1p-126F",
            "__DBL_MIN__ 0x1p-1022",
            "__FLT_EPSILON__ 0x1p-23F",
            "__DBL_EPSILON__ 0x1p-52",
            "__SCHAR_MAX__ 127",
            "__SHRT_MAX__ 32767",
            "__INT_MAX__ 2147483647",
            "__LONG_MAX__ 9223372036854775807L",
            "__LONG_LONG_MAX__ 9223372036854775807LL",
            "__STDC_NO_ATOMICS__ 1",
            // Redis can use GNU integer builtins without C11 _Atomic.
            "__ATOMIC_RELAXED 0",
            "__ATOMIC_CONSUME 1",
            "__ATOMIC_ACQUIRE 2",
            "__ATOMIC_RELEASE 3",
            "__ATOMIC_ACQ_REL 4",
            "__ATOMIC_SEQ_CST 5",
            "__STDC_NO_COMPLEX__ 1",
            "__SIZE_TYPE__ long unsigned int",
            "__PTRDIFF_TYPE__ long int",
            "__WCHAR_TYPE__ int",
            "__WCHAR_MAX__ 2147483647",
            "__WCHAR_MIN__ (-__WCHAR_MAX__ - 1)",
        ] {
            self.macros.define(&tokenize(def, loc)?, loc, false)?;
        }
        for (define, arg) in &self.options.definitions {
            if *define {
                let (name, value) = arg.split_once('=').unwrap_or((arg, "1"));
                let tokens = tokenize(&format!("{name} {value}"), loc)?;
                if self.macros.define(&tokens, loc, false)? {
                    let text = format!("'{name}' redefined");
                    self.note(Flag::Macro, "<command-line>", &text);
                }
            } else if is_ident(arg) {
                self.macros.undef(arg);
            } else {
                return Err(Failure::at(loc, "expected a macro name after -U"));
            }
        }
        self.macros.finish_predefined();
        Ok(())
    }

    // gcc predefines these too, but they would slow down every other file.
    fn atomic_types(&mut self, loc: Loc) -> Result<(), Failure> {
        for def in [
            "__CHAR16_TYPE__ short unsigned int",
            "__CHAR32_TYPE__ unsigned int",
            "__INT_LEAST8_TYPE__ signed char",
            "__INT_LEAST16_TYPE__ short int",
            "__INT_LEAST32_TYPE__ int",
            "__INT_LEAST64_TYPE__ long int",
            "__UINT_LEAST8_TYPE__ unsigned char",
            "__UINT_LEAST16_TYPE__ short unsigned int",
            "__UINT_LEAST32_TYPE__ unsigned int",
            "__UINT_LEAST64_TYPE__ long unsigned int",
            "__INT_FAST8_TYPE__ signed char",
            "__INT_FAST16_TYPE__ long int",
            "__INT_FAST32_TYPE__ long int",
            "__INT_FAST64_TYPE__ long int",
            "__UINT_FAST8_TYPE__ unsigned char",
            "__UINT_FAST16_TYPE__ long unsigned int",
            "__UINT_FAST32_TYPE__ long unsigned int",
            "__UINT_FAST64_TYPE__ long unsigned int",
            "__INTPTR_TYPE__ long int",
            "__UINTPTR_TYPE__ long unsigned int",
            "__INTMAX_TYPE__ long int",
            "__UINTMAX_TYPE__ long unsigned int",
            "__GCC_ATOMIC_BOOL_LOCK_FREE 2",
            "__GCC_ATOMIC_CHAR_LOCK_FREE 2",
            "__GCC_ATOMIC_CHAR16_T_LOCK_FREE 2",
            "__GCC_ATOMIC_CHAR32_T_LOCK_FREE 2",
            "__GCC_ATOMIC_WCHAR_T_LOCK_FREE 2",
            "__GCC_ATOMIC_SHORT_LOCK_FREE 2",
            "__GCC_ATOMIC_INT_LOCK_FREE 2",
            "__GCC_ATOMIC_LONG_LOCK_FREE 2",
            "__GCC_ATOMIC_LLONG_LOCK_FREE 2",
            "__GCC_ATOMIC_POINTER_LOCK_FREE 2",
            "__GCC_ATOMIC_TEST_AND_SET_TRUEVAL 1",
        ] {
            let tokens = tokenize(def, loc)?;
            if !self.macros.defined(&tokens[0].text) {
                self.macros.define(&tokens, loc, true)?;
            }
        }
        Ok(())
    }

    pub fn define_assembler(&mut self) -> Result<(), String> {
        let loc = Loc {
            file: 0,
            line: 1,
            column: 1,
        };
        tokenize("__ASSEMBLER__ 1", loc)
            .and_then(|tokens| self.macros.define(&tokens, loc, false))
            .map(|_| ())
            .map_err(|e| self.failure(e.loc, &e.msg))
    }

    fn once_path(&self, path: &Path) -> PathBuf {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        if let Some(check) = self.validation {
            check.once(path, &canonical);
        }
        canonical
    }

    /// Only byte alignment has a counterpart in the parser.
    fn pack(&mut self, text: &str, loc: Loc) -> Result<(), Failure> {
        let packed = &mut self.output.packed;
        let args: String = text.split_whitespace().collect();
        match args.as_str() {
            "()" => *packed = false,
            "(1)" => *packed = true,
            "(push)" => self.packs.push(*packed),
            "(push,1)" => self.packs.push(std::mem::replace(packed, true)),
            "(pop)" => {
                *packed = self
                    .packs
                    .pop()
                    .ok_or_else(|| Failure::at(loc, "#pragma pack(pop) without a push"))?;
            }
            _ => {
                return Err(Failure::at(
                    loc,
                    "only #pragma pack with an alignment of 1 is supported",
                ));
            }
        }
        Ok(())
    }

    fn pragma(&mut self, text: &str, loc: Loc, raw: bool) -> Result<(), Failure> {
        // Comments inside the string of an _Pragma survive line scanning.
        let mut text = text.trim_start();
        while let Some(comment) = text.strip_prefix("/*") {
            let (_, rest) = comment
                .split_once("*/")
                .ok_or_else(|| Failure::at(loc, "unterminated comment in pragma"))?;
            text = rest.trim_start();
        }
        let name = tokens::first_word(text);
        match name {
            "once" => {
                let path = PathBuf::from(&self.files[loc.file as usize].name);
                self.once.insert(self.once_path(&path));
            }
            "push_macro" | "pop_macro" => {
                let macro_name = text[name.len()..]
                    .trim_start()
                    .strip_prefix('(')
                    .and_then(|s| s.trim_start().strip_prefix('"')?.split_once('"'))
                    .filter(|(_, rest)| rest.trim_start().starts_with(')'))
                    .map(|(name, _)| name)
                    .ok_or_else(|| {
                        Failure::at(loc, format!("expected a macro name in quotes after {name}"))
                    })?;
                if name == "push_macro" {
                    self.macros.save(macro_name);
                } else {
                    self.macros.restore_saved(macro_name);
                }
            }
            // The next compiler applies the others or rejects them. Like gcc,
            // leave out what only matters before macro expansion.
            _ if raw => {
                let rest = text[name.len()..].trim_start();
                let done = name == "GCC"
                    && matches!(
                        tokens::first_word(rest),
                        "poison" | "system_header" | "dependency"
                    );
                if !done && !text.is_empty() {
                    let out = &mut self.output;
                    if out.last_line.take().is_some() {
                        out.bytes.push(b'\n');
                    }
                    out.bytes.extend(format!("#pragma {text}\n").bytes());
                }
            }
            "pack" => self.pack(&text["pack".len()..], loc)?,
            "ms_struct" | "scalar_storage_order" | "weak" | "redefine_extname" => {
                return Err(Failure::at(loc, format!("#pragma {name} is not supported")));
            }
            _ => {}
        }
        Ok(())
    }

    fn open(&mut self, path: PathBuf, contents: Contents, origin: Origin) -> Frame {
        if !self.files.is_empty() && (origin == Origin::User || self.options.system_dependencies) {
            if let Some(check) = self.validation {
                check.dependency(&path);
            }
            if self.options.dependencies.is_some() {
                self.options
                    .add_dependencies(&self.files[0].name, [path.clone()]);
            }
        }
        self.frame(path, contents, origin)
    }

    fn frame(&mut self, path: PathBuf, contents: Contents, origin: Origin) -> Frame {
        let filename = path.to_string_lossy().into_owned();
        let file = self.files.len() as u32;
        let system = origin == Origin::Installed;
        let lines = Reader::new(file, !self.options.no_trigraphs);
        self.files.push(Source {
            name: filename.clone(),
            system: origin != Origin::User,
            contents,
            lines: Default::default(),
            remaps: Vec::new(),
        });
        Frame {
            aliases: Vec::new(),
            path,
            filename,
            delta: 0,
            origin,
            next: None,
            system,
            input: FileInput {
                file,
                lines,
                guard: if file == 0 { Guard::None } else { Guard::Start },
                groups: Vec::new(),
                line: Vec::new(),
                boundary: false,
                system,
                recorder: None,
            },
        }
    }

    fn fill(&mut self, raw: bool) -> Result<(), Failure> {
        const BATCH: usize = 256;
        debug_assert!(self.output.tokens.is_empty());
        while let Some(frame) = self.stack.last_mut() {
            let input = &mut frame.input;
            let source = &self.files[input.file as usize];
            // Plain tokens need no macro hide sets. System tokens still
            // go through the declaration filter, even in this fast path.
            if !raw && self.rescan.idle() && !input.boundary {
                if input.line.is_empty() {
                    input.scan(source, &self.macros)?;
                }
                if !input.boundary {
                    while let Some(t) = input.line.last() {
                        if t.kind == TokenKind::Ident
                            && (t.text.as_bytes() == b"_Pragma" || self.macros.expandable(t))
                        {
                            // Defer user macros until the parser reaches them.
                            // System declarations must stay together.
                            if !frame.system && !self.output.tokens.is_empty() {
                                self.rescan.defer(input.line.pop().unwrap(), &self.macros);
                                return Ok(());
                            }
                            break;
                        }
                        let token = input.line.pop().unwrap();
                        if frame.system {
                            self.headers.feed(token, &mut self.output)?;
                        } else {
                            self.output.emit(&token, false)?;
                        }
                        if self.output.tokens.len() >= BATCH {
                            return Ok(());
                        }
                    }
                    if input.line.is_empty() {
                        continue;
                    }
                }
            }
            let builtins = Builtins {
                validation: self.validation,
                position: self.output.position(),
                system: frame.origin != Origin::User,
                file: &frame.filename,
                line_delta: frame.delta,
                date: &self.date,
                time: &self.time,
            };
            let mut next = || {
                self.rescan
                    .next(&self.macros, &builtins, || input.next(source, &self.macros))
            };
            let Some(token) = next()? else {
                if self.output.last_line.take().is_some() {
                    self.output.bytes.push(b'\n');
                }
                if !frame.system && !self.output.tokens.is_empty() {
                    return Ok(());
                }
                self.boundary(raw)?;
                if !self.output.aliases.is_empty() {
                    return Ok(());
                }
                continue;
            };
            if token.text.as_bytes() == b"_Pragma" {
                let invalid = || Failure::at(token.loc, "expected _Pragma(\"...\")");
                let open = next()?.ok_or_else(invalid)?;
                let arg = next()?.ok_or_else(invalid)?;
                let close = next()?.ok_or_else(invalid)?;
                let value = quoted_string(&arg.text).ok_or_else(invalid)?;
                if open.kind != TokenKind::LParen || close.kind != TokenKind::RParen {
                    return Err(invalid());
                }
                if value.contains('\\') {
                    let value = value.replace("\\\"", "\"").replace("\\\\", "\\");
                    self.pragma(&value, token.loc, raw)?;
                } else {
                    self.pragma(value, token.loc, raw)?;
                }
            } else if frame.system && !raw {
                self.headers.feed(token, &mut self.output)?;
            } else {
                self.output.emit(&token, raw)?;
            }
            if self.output.tokens.len() >= BATCH {
                break;
            }
        }
        Ok(())
    }

    fn boundary(&mut self, raw: bool) -> Result<(), Failure> {
        let mut frame = self.stack.pop().unwrap();
        let input = &mut frame.input;
        if !input.line.is_empty() {
            if let Some(recorder) = &mut input.recorder {
                if !recorder.directive(&input.line, &input.groups, &self.macros) {
                    let source = &self.files[input.file as usize];
                    input.stop_recording(source, &frame.aliases);
                }
            }
            let include = crate::stats::time_directive(|| self.directive(&mut frame, raw))?;
            if let Some(recorder) = &mut frame.input.recorder {
                recorder.directive_done(&self.macros);
            }
            frame.input.line.clear();
            frame.input.boundary = false;
            self.stack.push(frame);
            if let Some(mut child) = include {
                // Lookup, guard, once and depth checks have already run.
                // Recorded tokens lack the markers of an active pack.
                if !raw && self.rescan.idle() && !self.output.packed {
                    let contents = &self.files[child.input.file as usize].contents;
                    child.input.recorder = contents.recorder();
                    let once = contents.replay(
                        &mut child.input,
                        &mut self.macros,
                        &mut self.output,
                        child.system,
                    );
                    if once {
                        self.once.insert(self.once_path(&child.path));
                    }
                }
                self.stack.push(child);
            }
            return Ok(());
        }
        if let Some(g) = input.groups.last() {
            return Err(Failure::at(g.loc, "unterminated conditional directive"));
        }
        if let Some(mut recorder) = input.recorder.take() {
            recorder.guard = input.guard.clone();
            recorder.finish(
                &self.files[input.file as usize].contents,
                None,
                &frame.aliases,
            );
        }
        if let Guard::Closed(name) = std::mem::replace(&mut input.guard, Guard::None) {
            self.guards.insert(frame.path, name);
        }
        if self.stack.is_empty() && !raw {
            let text = self.files[0].contents.text();
            self.output.mark(Loc {
                file: 0,
                line: input.lines.line()
                    - u32::from(!text.is_empty() && !text.ends_with(['\n', '\r'])),
                column: text.rsplit(['\n', '\r']).next().unwrap().len() as u32 + 1,
            });
            self.output.tokens.push(lexer::Token {
                kind: TokenKind::Eof,
                start: self.output.position(),
                len: 0,
            });
        }
        Ok(())
    }

    fn directive(&mut self, frame: &mut Frame, raw: bool) -> Result<Option<Frame>, Failure> {
        let path = &frame.path;
        let line = &frame.input.line;
        if line.len() == 1 {
            return Ok(None);
        }
        let groups = &mut frame.input.groups;
        let active = groups.last().is_none_or(|g| g.active);
        let builtins = Builtins {
            validation: self.validation,
            position: self.output.position(),
            system: frame.origin != Origin::User,
            file: &frame.filename,
            line_delta: frame.delta,
            date: &self.date,
            time: &self.time,
        };
        let loc = line[0].loc;
        let directive = line[1].text.as_ref();
        let args = &line[2..];
        let identifier = || match args {
            [name] if name.kind == TokenKind::Ident => Ok(name.text.as_ref()),
            _ => Err(Failure::at(
                loc,
                format!("expected one identifier after #{directive}"),
            )),
        };
        let empty = || {
            if args.is_empty() {
                Ok(())
            } else {
                Err(Failure::at(
                    args[0].loc,
                    format!("unexpected tokens after #{directive}"),
                ))
            }
        };
        match directive {
            "if" | "ifdef" | "ifndef" => {
                let yes = active
                    && if directive == "if" {
                        self.test(args, &builtins, loc, path)?
                    } else {
                        self.macros.defined(identifier()?) != (directive == "ifndef")
                    };
                groups.push(Group {
                    parent: active,
                    taken: yes,
                    active: yes,
                    seen_else: false,
                    loc,
                });
            }
            "elif" | "else" => {
                let g = groups
                    .last_mut()
                    .ok_or_else(|| Failure::at(loc, format!("#{directive} without #if")))?;
                if g.seen_else {
                    return Err(Failure::at(loc, format!("#{directive} after #else")));
                }
                if directive == "else" {
                    empty()?;
                    g.seen_else = true;
                }
                g.active = g.parent
                    && !g.taken
                    && (g.seen_else || self.test(args, &builtins, loc, path)?);
                g.taken |= g.active;
            }
            "endif" => {
                empty()?;
                groups
                    .pop()
                    .ok_or_else(|| Failure::at(loc, "#endif without #if"))?;
            }
            _ if !active => {}
            "define" => {
                // Like gcc, let the source override a predefined macro
                // or a build's -D option, and
                // print no warning for a system header.
                let replaced = self.macros.define(args, loc, frame.system)?;
                if replaced && frame.origin == Origin::User {
                    let text = format!("'{}' redefined", args[0].text);
                    self.note(Flag::Macro, &frame.place(loc), &text);
                }
            }
            "undef" => self.macros.undef(identifier()?),
            "include" | "include_next" => {
                let (name, quoted) = self.header(args, &builtins, loc)?;
                // In the main file, gcc treats #include_next as #include.
                let next = (directive == "include_next" && loc.file != 0)
                    .then(|| frame.next.unwrap_or(self.start(quoted)));
                let Found {
                    path: target,
                    origin,
                    next,
                } = self
                    .find(path, &name, quoted, frame.origin, next)
                    .ok_or_else(|| Failure::at(loc, format!("header '{name}' not found")))?;
                if self
                    .guards
                    .get(&target)
                    .is_some_and(|name| self.macros.defined(name))
                {
                    return Ok(None);
                }
                if !self.once.is_empty() && self.once.contains(&self.once_path(&target)) {
                    return Ok(None);
                }
                if origin != Origin::User && name == "stdatomic.h" {
                    self.atomic_types(loc)?;
                }
                if self.stack.len() >= 128 {
                    return Err(Failure::at(loc, "include nesting exceeds 128 files"));
                }
                let included = Metric::HeaderRead
                    .time(|| {
                        Contents::read(
                            &target,
                            self.options,
                            &mut self.local_headers,
                            self.validation,
                        )
                    })
                    .map_err(|e| {
                        Failure::at(loc, format!("cannot read '{}': {e}", target.display()))
                    })?;
                if let Some(check) = self.validation {
                    check.header(&target, included.source());
                }
                let mut child = self.open(target, included, origin);
                child.next = next;
                return Ok(Some(child));
            }
            "error" => return Err(Failure::at(loc, format!("#error {}", spell(args)))),
            "warning" => {
                self.note(Flag::Cpp, &frame.place(loc), &spell(args));
            }
            "pragma" => self.pragma(&spell(args), loc, raw)?,
            "line" => {
                let args = self.macros.expand(args.to_vec(), &builtins)?;
                let number = args
                    .first()
                    .and_then(|t| t.text.parse::<u32>().ok())
                    .filter(|&n| n > 0 && n <= i32::MAX as u32)
                    .ok_or_else(|| {
                        Failure::at(loc, "expected a positive line number after #line")
                    })?;
                if let [_, name] = &args[..] {
                    frame.filename = line_filename(name)?;
                } else if args.len() != 1 {
                    return Err(Failure::at(loc, "invalid #line directive"));
                }
                let next = frame.input.lines.line();
                frame.delta = i64::from(number) - i64::from(next);
                self.files[frame.input.file as usize].remaps.push((
                    next,
                    number,
                    frame.filename.clone(),
                ));
            }
            _ => {
                return Err(Failure::at(
                    loc,
                    format!("unknown preprocessor directive '#{directive}'"),
                ));
            }
        }
        Ok(None)
    }

    fn test(
        &self,
        args: &[Token],
        builtins: &Builtins<'_>,
        loc: Loc,
        path: &Path,
    ) -> Result<bool, Failure> {
        let include = |name: &[Token], loc: Loc| {
            let (name, quoted) = self.header(name, builtins, loc)?;
            Ok(self.find(path, &name, quoted, Origin::User, None).is_some())
        };
        let mut tokens = Vec::with_capacity(args.len());
        let mut i = 0;
        while i < args.len() {
            let t = &args[i];
            if self.macros.has_include(&t.text)
                && args.get(i + 1).is_some_and(|t| t.kind == TokenKind::LParen)
            {
                let end = args[i + 2..]
                    .iter()
                    .position(|t| t.kind == TokenKind::RParen)
                    .ok_or_else(|| Failure::at(t.loc, "unterminated __has_include"))?
                    + i
                    + 2;
                let found = include(&args[i + 2..end], t.loc)?;
                tokens.push(Token::new(
                    TokenKind::Number,
                    if found { "1" } else { "0" },
                    t.space,
                    t.loc,
                ));
                i = end + 1;
            } else {
                tokens.push(t.clone());
                i += 1;
            }
        }
        condition::evaluate(tokens, &self.macros, builtins, loc, &include)
    }

    fn header(
        &self,
        args: &[Token],
        builtins: &Builtins<'_>,
        loc: Loc,
    ) -> Result<(String, bool), Failure> {
        let expanded;
        let args = if args
            .first()
            .is_some_and(|t| t.text.as_ref() == "<" || t.text.starts_with('"'))
        {
            args
        } else {
            expanded = self.macros.expand(args.to_vec(), builtins)?;
            &expanded
        };
        match args {
            [s] if quoted_string(&s.text).is_some_and(|s| !s.is_empty()) => {
                Ok((quoted_string(&s.text).unwrap().to_string(), true))
            }
            [a, body @ .., b]
                if a.text.as_ref() == "<"
                    && b.text.as_ref() == ">"
                    && !body.is_empty()
                    && !body.iter().any(|t| t.text.as_ref() == ">") =>
            {
                Ok((spell(body), false))
            }
            _ => Err(Failure::at(
                loc,
                "expected a quoted or angle-bracket header name",
            )),
        }
    }

    // Only quoted names search the -iquote directories.
    fn start(&self, quoted: bool) -> usize {
        if quoted { 0 } else { self.options.quoted.len() }
    }

    fn find(
        &self,
        path: &Path,
        name: &str,
        quoted: bool,
        origin: Origin,
        next: Option<usize>,
    ) -> Option<Found> {
        let search = Search {
            path,
            name,
            quoted,
            origin,
            start: next.unwrap_or(self.start(quoted)),
            next: next.is_some(),
            folders: &self.folders,
        };
        Metric::Lookup.time(|| {
            // A quoted name also depends on the including directory and
            // inherits its origin. Keep the history per source.
            let key = match path.parent().and_then(Path::to_str) {
                _ if next.is_some() => None,
                _ if !quoted => Some(name.to_owned()),
                Some(dir) => Some(format!("{dir}\0{}{name}", origin as u8)),
                None => None,
            };
            let Some(key) = key else {
                return search.resolve(self.options, self.validation);
            };
            if let Some(hit) = self.found_headers.borrow().get(&key) {
                return Some(hit.clone());
            }
            let hit = search.resolve(self.options, self.validation)?;
            self.found_headers.borrow_mut().insert(key, hit.clone());
            Some(hit)
        })
    }
}

struct Search<'a> {
    path: &'a Path,
    name: &'a str,
    quoted: bool,
    origin: Origin,
    start: usize,
    next: bool,
    folders: &'a std::cell::RefCell<HashMap<PathBuf, bool>>,
}

impl Search<'_> {
    // Report every candidate, including those behind negative
    // __has_include probes and headers skipped by their guard.
    fn resolve(&self, options: &Options, check: Option<&Validation>) -> Option<Found> {
        let is_file = |path: &Path| {
            let found = path.is_file();
            if let Some(check) = check {
                check.probe(path, found);
            }
            found
        };
        let Self {
            path,
            name,
            quoted,
            origin,
            start,
            next,
            folders,
        } = *self;
        // Most system headers are in a folder that only one directory has.
        // Look for the folder once, not for every header in it.
        let folder = name.split_once('/').map(|(folder, _)| folder);
        let is_file_in = |dir: &Path, candidate: &Path| {
            let folder = folder
                .filter(|name| !name.is_empty())
                .map(|name| dir.join(name));
            if let Some(folder) = folder {
                let mut folders = folders.borrow_mut();
                if !*folders
                    .entry(folder)
                    .or_insert_with_key(|path| path.is_dir())
                {
                    if let Some(check) = check {
                        check.probe(candidate, false);
                    }
                    return false;
                }
            }
            is_file(candidate)
        };
        let name = Path::new(name);
        if name.is_absolute() {
            return is_file(name).then(|| Found {
                path: name.to_owned(),
                origin: Origin::User,
                next: None,
            });
        }
        if quoted && !next {
            let candidate = path.parent()?.join(name);
            if is_file(&candidate) {
                return Some(Found {
                    path: candidate,
                    origin,
                    next: Some(0),
                });
            }
        }
        let quotes = options.quoted.len();
        let first = if start < quotes { 0 } else { quotes };
        let mut position = 0;
        let mut passed = Vec::new();
        let mut look = |dir: &Path, origin| {
            position += 1;
            if next {
                // gcc drops a repeated directory from its list, whatever its
                // spelling. Searching it again would find the including header.
                let id = dir.canonicalize().unwrap_or_else(|_| dir.to_owned());
                let repeated = passed.contains(&id);
                if position > first {
                    passed.push(id);
                }
                if repeated {
                    return None;
                }
            }
            if position <= start {
                return None;
            }
            let candidate = dir.join(name);
            is_file_in(dir, &candidate).then_some(Found {
                path: candidate,
                origin,
                next: Some(position),
            })
        };
        let mut search = |dirs: &[PathBuf], origin| {
            dirs.iter().find_map(|dir| {
                let installed = origin == Origin::System && installed_directory(dir);
                look(dir, if installed { Origin::Installed } else { origin })
            })
        };
        let found = search(&options.quoted, Origin::User)
            .or_else(|| search(&options.includes, Origin::User))
            .or_else(|| search(&options.system, Origin::System));
        if found.is_some() {
            return found;
        }
        if options.no_standard_includes {
            return search(&options.after, Origin::System);
        }
        let gcc_dir = compiler_dir();
        if let Some(check) = check {
            check.compiler(gcc_dir);
        }
        let [local, target, common] = INSTALLED;
        for dir in [
            Path::new(local),
            gcc_dir,
            Path::new(target),
            Path::new(common),
        ] {
            // Without an installed gcc its directory is empty.
            if dir.is_absolute() {
                if let Some(found) = look(dir, Origin::Installed) {
                    return Some(found);
                }
            }
        }
        options
            .after
            .iter()
            .find_map(|dir| look(dir, Origin::System))
    }
}

const INSTALLED: [&str; 3] = [
    "/usr/local/include",
    "/usr/include/x86_64-linux-gnu",
    "/usr/include",
];

/// Whether the search looks in this directory without an option.
pub fn installed_directory(dir: &Path) -> bool {
    INSTALLED.iter().any(|known| dir == Path::new(known))
}

// Locate installed compiler headers once for all translation units.
// On standard Linux layouts this works even without gcc on PATH.
pub fn compiler_dir() -> &'static Path {
    static COMPILER_INCLUDE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    COMPILER_INCLUDE.get_or_init(compiler_include)
}

fn compiler_include() -> PathBuf {
    let targets = [
        "x86_64-linux-gnu",
        "x86_64-pc-linux-gnu",
        "x86_64-redhat-linux",
    ];
    for target in targets {
        let Ok(versions) = fs::read_dir(Path::new("/usr/lib/gcc").join(target)) else {
            continue;
        };
        let latest = versions
            .flatten()
            .filter_map(|entry| {
                let version = entry
                    .file_name()
                    .to_str()?
                    .split('.')
                    .next()?
                    .parse::<u32>()
                    .ok()?;
                let dir = entry.path().join("include");
                dir.join("stddef.h").is_file().then_some((version, dir))
            })
            .max();
        if let Some((_, dir)) = latest {
            return dir;
        }
    }
    std::process::Command::new("gcc")
        .arg("-print-file-name=include")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .unwrap_or_default()
}

fn spell(tokens: &[Token]) -> String {
    let mut result = String::new();
    for t in tokens {
        if t.space && !result.is_empty() {
            result.push(' ');
        }
        result.push_str(&t.text);
    }
    result
}

// #line takes a string literal, unlike a quoted #include header name.
// Store the decoded filename so __FILE__ can quote it exactly once.
fn line_filename(name: &Token) -> Result<String, Failure> {
    if name.kind != TokenKind::StringLiteral {
        return Err(Failure::at(
            name.loc,
            "expected a filename after line number",
        ));
    }
    let literal = lexer::Token {
        kind: name.kind,
        start: 0,
        len: name.text.len() as u32,
    };
    let mut bytes = Vec::new();
    lexer::decode_literal(name.text.as_bytes(), literal, |byte| bytes.push(byte)).map_err(
        |error| {
            let mut loc = name.loc;
            loc.column = loc.column.saturating_add(error.pos.unwrap_or(0));
            Failure::at(loc, error.msg.clone())
        },
    )?;
    if bytes.contains(&0) {
        return Err(Failure::at(name.loc, "null byte in #line filename"));
    }
    String::from_utf8(bytes).map_err(|_| Failure::at(name.loc, "invalid UTF-8 in #line filename"))
}

fn quoted_string(s: &str) -> Option<&str> {
    s.strip_prefix('"')?.strip_suffix('"')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refill_stops_before_the_next_macro_invocation() {
        let options = Options::default();
        let mut warnings = Vec::new();
        let src = b"#define F(x) x\nint x = F(42); F(1,2)\n#warning past the error\n";
        let mut pp = Preprocessor::new("test.c", src.to_vec(), &options, &mut warnings).unwrap();
        pp.fill(false).unwrap();
        assert_eq!(pp.output.bytes, b"intx=");
        pp.output.tokens.clear();
        pp.fill(false).unwrap();
        assert_eq!(pp.output.bytes, b"intx=42;");
        pp.output.tokens.clear();
        let err = pp.fill(false).unwrap_err();
        assert_eq!(err.msg, "macro 'F' expects 1 argument, got 2");
        assert!(warnings.is_empty());
    }

    #[test]
    fn rejected_declaration_does_not_complete_a_forward_tag() {
        let loc = Loc {
            file: 0,
            line: 1,
            column: 1,
        };
        let mut headers = headers::Declarations::default();
        let mut out = Output::default();
        // Fail after creating an array layout and a function signature. The
        // next definition must get a fresh size, even with the same tag ID.
        let system = "\
            struct Cell; \
            typedef struct Cell { char x; } Pair[2], *(*Callback)(int), *; \
            enum { Width = 1, Broken = }; \
            enum { Width = 16 }; \
            struct Cell { long x; }; \
            typedef struct Cell Pair[2]; \
            typedef int (*Callback)(int); \
            struct Box { _Static_assert(sizeof(Pair) == Width, \"stale array\"); \
                         Pair pair; Callback cb; };";
        for t in tokenize(system, loc).unwrap() {
            headers.feed(t, &mut out).unwrap();
        }
        let user = "_Static_assert(sizeof(struct Box) == 24, \"wrong layout\");";
        for t in tokenize(user, loc).unwrap() {
            out.emit(&t, false).unwrap();
        }
        headers.filter(
            &mut crate::parser::HeaderTypes::default(),
            &out.bytes,
            0,
            &mut out.tokens,
        );
        let mut parser =
            crate::parser::Parser::new(lexer::Lexer::declaration(&out.bytes, 0, &out.tokens))
                .unwrap();
        assert!(
            parser
                .next_function(&mut crate::ast::Ast::default(), None)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn guarded_header_is_read_again_only_after_undef() {
        let path = "tests/run/pp_guard_undef.c";
        let options = Options::default();
        let mut warnings = Vec::new();
        let mut result =
            Preprocessor::new(path, fs::read(path).unwrap(), &options, &mut warnings).unwrap();
        result.fill(true).unwrap();
        assert_eq!(result.files.len(), 3); // main file and two reads of guarded.h
    }
}
