//! Preprocess one translation unit, sharing macro definitions across includes
//! but keeping conditional groups and physical source positions file-local.

mod condition;
mod headers;
mod macros;
mod tokens;

use crate::diag::{Error, Loc};
use crate::lexer::{self, LocatedToken, TokenKind};
use crate::stats::Metric;
use macros::Macros;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokens::{Lines, Spelling, is_ident, tokenize};

#[derive(Default)]
pub struct Options {
    pub includes: Vec<PathBuf>,
    pub definitions: Vec<(bool, String)>,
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
    file: &'a str,
    line_delta: i64,
    date: &'a str,
    time: &'a str,
}

struct Source {
    name: String,
    text: Rc<String>,
    // First physical line affected, replacement line number and filename.
    remaps: Vec<(u32, u32, String)>,
}

#[derive(Default)]
pub struct Output {
    pub bytes: Vec<u8>,
    files: Vec<Source>,
    pub tokens: Vec<LocatedToken>,
}

impl Output {
    fn emit(&mut self, tokens: &[Token], raw: bool) -> Result<(), Failure> {
        if !raw {
            self.tokens.reserve(tokens.len());
        }
        let mut last = None;
        for token in tokens {
            let loc = token.loc;
            if self.bytes.len() + token.text.as_bytes().len() + 2 >= u32::MAX as usize {
                return Err(Failure::at(loc, "preprocessed file is too large"));
            }
            let spelling: &[u8] = match token.text.as_bytes() {
                b"<:" => b"[",
                b":>" => b"]",
                b"<%" => b"{",
                b"%>" => b"}",
                text => text,
            };
            if raw {
                // Keep replacement tokens separate when -E output is read back.
                if let Some(line) = last {
                    self.bytes.push(if line == loc.line { b' ' } else { b'\n' });
                }
                last = Some(loc.line);
            } else {
                // The parser borrows spellings from one compact buffer. Token
                // boundaries and physical positions travel with the tokens.
                // Keywords remain eligible macro names until expansion ends.
                let kind = if token.kind == TokenKind::Ident {
                    lexer::word_kind(spelling)
                } else {
                    token.kind
                };
                self.tokens.push(LocatedToken {
                    token: lexer::Token {
                        kind,
                        start: self.bytes.len() as u32,
                        len: spelling.len() as u32,
                    },
                    loc,
                });
            }
            self.bytes.extend_from_slice(spelling);
        }
        if last.is_some() {
            self.bytes.push(b'\n');
        }
        Ok(())
    }

    fn diagnostic(&self, loc: Loc, msg: &str) -> String {
        let src = &self.files[loc.file as usize];
        let (file, line) = src
            .remaps
            .iter()
            .rev()
            .find(|r| r.0 <= loc.line)
            .map_or((src.name.as_str(), loc.line), |(start, number, name)| {
                (name.as_str(), number + (loc.line - start))
            });
        let text = src
            .text
            .split('\n')
            .nth((loc.line - 1) as usize)
            .unwrap_or("");
        Error::at_line(
            file,
            line as usize,
            text.as_bytes(),
            loc.column as usize - 1,
            msg,
        )
    }

    pub fn render(&self, error: &Error) -> String {
        if let Some(pos) = error.pos {
            let i = self.tokens.partition_point(|t| t.token.start <= pos);
            if i > 0 {
                let LocatedToken { token, mut loc } = self.tokens[i - 1];
                loc.column = loc.column.saturating_add(pos - token.start);
                return self.diagnostic(loc, &error.msg);
            }
        }
        error.render(&self.files[0].name, &self.bytes)
    }
}

struct Group {
    parent: bool,
    taken: bool,
    active: bool,
    seen_else: bool,
    loc: Loc,
}

// Only commit a guard after seeing the entire file. A second outer
// branch or any tokens outside the group can matter on the next include.
enum Guard {
    Start,
    Ifndef(String),
    Defined(String),
    Closed(String),
    None,
}

impl Guard {
    fn observe(&mut self, line: &[Token], depth: usize) {
        use Guard::*;
        let directive = match line {
            [hash, name, ..] if matches!(hash.text.as_ref(), "#" | "%:") => name.text.as_ref(),
            _ => "",
        };
        match self {
            Start if directive == "ifndef" && line.len() == 3 => {
                *self = Ifndef(line[2].text.to_string());
            }
            Ifndef(name)
                if directive == "define"
                    && line.get(2).is_some_and(|t| t.text.as_ref() == name) =>
            {
                *self = Defined(std::mem::take(name));
            }
            Defined(_) if depth > 1 => {}
            Defined(name) if directive == "endif" => *self = Closed(std::mem::take(name)),
            Defined(_) if !matches!(directive, "else" | "elif") => {}
            _ => *self = None,
        }
    }
}

struct Preprocessor<'a> {
    options: &'a Options,
    warnings: &'a mut Vec<String>,
    raw: bool,
    output: Output,
    macros: Macros,
    once: HashSet<PathBuf>,
    guards: HashMap<PathBuf, String>,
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
        || src.contains(&b'#')
        || src.windows(2).any(|p| {
            matches!(
                p,
                b"__" | b"%:" | b"<:" | b"<%" | b":>" | b"%>" | b"\\\n" | b"\\\r" | b"_L" | b"_P"
            )
        })
}

pub fn run(
    path: &str,
    src: Vec<u8>,
    options: &Options,
    raw: bool,
    warnings: &mut Vec<String>,
) -> Result<Output, String> {
    let (date, time) = timestamp();
    let mut pp = Preprocessor {
        options,
        warnings,
        raw,
        output: Output::default(),
        macros: Macros::default(),
        once: HashSet::new(),
        guards: HashMap::new(),
        headers: headers::Declarations::default(),
        date,
        time,
    };
    let text = String::from_utf8(src).map_err(|e| {
        Error::at(
            e.utf8_error().valid_up_to() as u32,
            "invalid UTF-8 in preprocessor input",
        )
        .render(path, e.as_bytes())
    })?;
    let start = Loc {
        file: 0,
        line: 1,
        column: 1,
    };
    let result = pp
        .setup(start)
        .and_then(|()| pp.file(Path::new(path), Rc::new(text), false, 0));
    match result {
        Ok(()) => {
            Metric::Filter.time(|| pp.headers.filter(&mut pp.output));
            Ok(pp.output)
        }
        Err(e) if pp.output.files.is_empty() => Err(format!("kqcc: error: {}\n", e.msg)),
        Err(e) => Err(pp.output.diagnostic(e.loc, &e.msg)),
    }
}

impl Preprocessor<'_> {
    fn setup(&mut self, loc: Loc) -> Result<(), Failure> {
        for def in [
            "__STDC__ 1",
            "__STDC_VERSION__ 201112L",
            "__STDC_HOSTED__ 1",
            "__STRICT_ANSI__ 1",
            "__linux__ 1",
            "__unix__ 1",
            "__x86_64__ 1",
            "__amd64__ 1",
            "__LP64__ 1",
            "_LP64 1",
            "__KQCC__ 1",
            "__SIZEOF_POINTER__ 8",
            "__SIZEOF_INT__ 4",
            "__SIZEOF_LONG__ 8",
            "__SIZEOF_LONG_LONG__ 8",
            "__SIZEOF_SHORT__ 2",
            "__SIZEOF_FLOAT__ 4",
            "__SIZEOF_DOUBLE__ 8",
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
            "__STDC_NO_COMPLEX__ 1",
            "__STDC_NO_THREADS__ 1",
            "__STDC_NO_VLA__ 1",
            "__SIZE_TYPE__ long unsigned int",
            "__PTRDIFF_TYPE__ long int",
            "__WCHAR_TYPE__ int",
            "__WCHAR_MAX__ 2147483647",
            "__WCHAR_MIN__ (-__WCHAR_MAX__ - 1)",
        ] {
            self.macros.define(&tokenize(def, loc)?, loc)?;
        }
        for (define, arg) in &self.options.definitions {
            if *define {
                let (name, value) = arg.split_once('=').unwrap_or((arg, "1"));
                self.macros
                    .define(&tokenize(&format!("{name} {value}"), loc)?, loc)?;
            } else if is_ident(arg) {
                self.macros.undef(arg);
            } else {
                return Err(Failure::at(loc, "expected a macro name after -U"));
            }
        }
        Ok(())
    }

    fn pragma(&mut self, text: &str, loc: Loc) -> Result<(), Failure> {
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
                let path = PathBuf::from(&self.output.files[loc.file as usize].name);
                self.once.insert(path.canonicalize().unwrap_or(path));
            }
            "pack" | "ms_struct" | "scalar_storage_order" => {
                return Err(Failure::at(loc, format!("#pragma {name} is not supported")));
            }
            _ => {}
        }
        Ok(())
    }

    fn flush(
        &mut self,
        pending: &mut Vec<Token>,
        builtins: &Builtins<'_>,
        system: bool,
    ) -> Result<(), Failure> {
        if pending.is_empty() {
            return Ok(());
        }
        let mut expanded = self.macros.expand(std::mem::take(pending), builtins)?;
        if expanded.iter().any(|t| t.text.as_bytes() == b"_Pragma") {
            let mut input = expanded.into_iter();
            expanded = Vec::new();
            while let Some(t) = input.next() {
                if t.text.as_ref() != "_Pragma" {
                    expanded.push(t);
                    continue;
                }
                let invalid = || Failure::at(t.loc, "expected _Pragma(\"...\")");
                let open = input.next().ok_or_else(invalid)?;
                let arg = input.next().ok_or_else(invalid)?;
                let close = input.next().ok_or_else(invalid)?;
                let value = quoted_string(&arg.text).ok_or_else(invalid)?;
                if open.text.as_ref() != "(" || close.text.as_ref() != ")" {
                    return Err(invalid());
                }
                self.pragma(value, t.loc)?;
            }
        }
        if system && !self.raw {
            Metric::Filter.time(|| self.headers.feed(expanded.drain(..), &mut self.output))?;
        } else {
            self.output.emit(&expanded, self.raw)?;
            expanded.clear();
        }
        *pending = expanded;
        Ok(())
    }

    fn file(
        &mut self,
        path: &Path,
        text: Rc<String>,
        system: bool,
        depth: usize,
    ) -> Result<(), Failure> {
        let name = path.to_string_lossy().into_owned();
        let file = self.output.files.len() as u32;
        self.output.files.push(Source {
            name: name.clone(),
            text: text.clone(),
            remaps: Vec::new(),
        });
        let mut lines = Lines::new(&text, file);
        let mut guard = if depth == 0 {
            Guard::None
        } else {
            Guard::Start
        };
        let mut groups: Vec<Group> = Vec::new();
        let mut pending = Vec::new();
        let mut line = Vec::new();
        let mut filename = name;
        let mut delta = 0;
        let date = self.date.clone();
        let time = self.time.clone();
        loop {
            let active = groups.last().is_none_or(|g| g.active);
            let builtins = Builtins {
                file: &filename,
                line_delta: delta,
                date: &date,
                time: &time,
            };
            if !Metric::Tokenize.time(|| lines.next(groups.last(), &mut line))? {
                self.flush(&mut pending, &builtins, system)?;
                break;
            };
            Metric::Tokens.add(line.len());
            if line.is_empty() {
                continue;
            }
            if !matches!(guard, Guard::None) {
                guard.observe(&line, groups.len());
            }
            if !matches!(line[0].text.as_bytes(), b"#" | b"%:") {
                if active {
                    if !pending.is_empty() {
                        line[0].space = true;
                    }
                    pending.append(&mut line);
                }
                continue;
            }
            self.flush(&mut pending, &builtins, system)?;
            if line.len() == 1 {
                continue;
            }
            let loc = line[0].loc;
            let directive = line[1].text.as_ref();
            let args = &line[2..];
            let identifier = || match args {
                [name] if is_ident(&name.text) => Ok(name.text.as_ref()),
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
                "define" => self.macros.define(args, loc)?,
                "undef" => self.macros.undef(identifier()?),
                "include" | "include_next" => {
                    let (name, quoted) = self.header(args, &builtins, loc)?;
                    let (target, installed) = self
                        .find(path, &name, quoted, system, directive == "include_next")
                        .ok_or_else(|| Failure::at(loc, format!("header '{name}' not found")))?;
                    if self
                        .guards
                        .get(&target)
                        .is_some_and(|name| self.macros.defined(name))
                    {
                        continue;
                    }
                    if !self.once.is_empty()
                        && self
                            .once
                            .contains(&target.canonicalize().unwrap_or_else(|_| target.clone()))
                    {
                        continue;
                    }
                    if depth >= 128 {
                        return Err(Failure::at(loc, "include nesting exceeds 128 files"));
                    }
                    let included = Metric::HeaderRead
                        .time(|| fs::read_to_string(&target))
                        .map_err(|e| {
                            Failure::at(loc, format!("cannot read '{}': {e}", target.display()))
                        })?;
                    Metric::Headers.add(1);
                    Metric::HeaderBytes.add(included.len());
                    self.file(&target, Rc::new(included), installed, depth + 1)?;
                }
                "error" => return Err(Failure::at(loc, format!("#error {}", spell(args)))),
                "warning" => self.warnings.push(format!(
                    "{filename}:{}: warning: {}",
                    i64::from(loc.line) + delta,
                    spell(args)
                )),
                "pragma" => self.pragma(&spell(args), loc)?,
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
                        filename = quoted_string(&name.text)
                            .ok_or_else(|| {
                                Failure::at(name.loc, "expected a filename after line number")
                            })?
                            .to_owned();
                    } else if args.len() != 1 {
                        return Err(Failure::at(loc, "invalid #line directive"));
                    }
                    delta = i64::from(number) - i64::from(lines.line);
                    self.output.files[file as usize].remaps.push((
                        lines.line,
                        number,
                        filename.clone(),
                    ));
                }
                _ => {
                    return Err(Failure::at(
                        loc,
                        format!("unknown preprocessor directive '#{directive}'"),
                    ));
                }
            }
        }
        if let Some(g) = groups.last() {
            return Err(Failure::at(g.loc, "unterminated conditional directive"));
        }
        if let Guard::Closed(name) = guard {
            self.guards.insert(path.to_owned(), name);
        }
        if depth == 0 && !self.raw {
            let eof = Loc {
                file,
                line: lines.line - u32::from(!text.is_empty() && !text.ends_with(['\n', '\r'])),
                column: text.rsplit(['\n', '\r']).next().unwrap().len() as u32 + 1,
            };
            self.output.tokens.push(LocatedToken {
                token: lexer::Token {
                    kind: lexer::TokenKind::Eof,
                    start: self.output.bytes.len() as u32,
                    len: 0,
                },
                loc: eof,
            });
        }
        Ok(())
    }

    fn test(
        &mut self,
        args: &[Token],
        builtins: &Builtins<'_>,
        loc: Loc,
        path: &Path,
    ) -> Result<bool, Failure> {
        let mut tokens = Vec::with_capacity(args.len());
        let mut i = 0;
        while i < args.len() {
            let t = &args[i];
            if t.text.as_ref() == "__has_include"
                && args.get(i + 1).is_some_and(|t| t.text.as_ref() == "(")
            {
                let end = args[i + 2..]
                    .iter()
                    .position(|t| t.text.as_ref() == ")")
                    .ok_or_else(|| Failure::at(t.loc, "unterminated __has_include"))?
                    + i
                    + 2;
                let (name, quoted) = self.header(&args[i + 2..end], builtins, t.loc)?;
                let found = self.find(path, &name, quoted, false, false).is_some();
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
        condition::evaluate(tokens, &self.macros, builtins, loc)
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

    fn find(
        &mut self,
        path: &Path,
        name: &str,
        quoted: bool,
        system: bool,
        next: bool,
    ) -> Option<(PathBuf, bool)> {
        let _timer = Metric::Lookup.start();
        let name = Path::new(name);
        if name.is_absolute() {
            return name.is_file().then(|| (name.to_owned(), false));
        }
        if quoted && !next {
            let candidate = path.parent()?.join(name);
            if candidate.is_file() {
                return Some((candidate, system));
            }
        }
        let mut skip = next;
        for dir in &self.options.includes {
            if skip {
                skip = path.parent() != Some(dir.as_path());
                continue;
            }
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some((candidate, false));
            }
        }
        // Locate installed compiler headers once for all translation units.
        // On standard Linux layouts this works even without gcc on PATH.
        static COMPILER_INCLUDE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        let gcc_dir = COMPILER_INCLUDE.get_or_init(compiler_include);
        for dir in [
            Path::new("/usr/local/include"),
            gcc_dir.as_path(),
            Path::new("/usr/include/x86_64-linux-gnu"),
            Path::new("/usr/include"),
        ] {
            if skip {
                skip = path.parent() != Some(dir);
                continue;
            }
            if !dir.is_absolute() {
                continue;
            }
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some((candidate, true));
            }
        }
        None
    }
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

fn quoted_string(s: &str) -> Option<&str> {
    s.strip_prefix('"')?.strip_suffix('"')
}

#[cfg(test)]
mod tests {
    use super::*;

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
        headers
            .feed(tokenize(system, loc).unwrap().into_iter(), &mut out)
            .unwrap();
        let user = "_Static_assert(sizeof(struct Box) == 24, \"wrong layout\");";
        out.emit(&tokenize(user, loc).unwrap(), false).unwrap();
        headers.filter(&mut out);
        let mut parser = crate::parser::Parser::new(&out.bytes, Some(&out.tokens)).unwrap();
        assert!(
            parser
                .next_function(&mut crate::ast::Ast::default())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn guarded_header_is_read_again_only_after_undef() {
        let path = "tests/run/pp_guard_undef.c";
        let result = run(
            path,
            fs::read(path).unwrap(),
            &Options::default(),
            false,
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(result.files.len(), 3); // main file and two reads of guarded.h
    }
}
