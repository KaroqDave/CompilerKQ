//! Compile errors and how they are shown to the user.

use crate::types::Ty;
use std::fmt::Write;
use std::io::IsTerminal;
use std::sync::atomic::{AtomicU8, Ordering};

/// Physical position before macro expansion and #line remapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Loc {
    pub file: u32,
    pub line: u32,
    pub column: u32,
}

/// A compile error, optionally tied to a byte offset in the source file.
/// The parser returns a result for every token, so an error takes only one
/// pointer there.
#[derive(Debug)]
pub struct Error(Box<Details>);

#[derive(Debug)]
pub struct Details {
    pub pos: Option<u32>,
    /// The end of the offending range, if it is more than a token.
    pub until: Option<u32>,
    pub msg: String,
    /// Other places that explain the error.
    pub notes: Vec<(u32, String)>,
    pub question: Option<Question>,
}

/// What could explain an error. Most parser errors while probing a system
/// header are dropped, so only look for the answer once one is final.
#[derive(Debug)]
pub enum Question {
    /// Which names resemble this one.
    Variable(String),
    Function(String),
    Type(String),
    Member(String, Ty),
    /// Where this name was declared before.
    Previous(String),
    PreviousTag(Ty),
    /// Why this was expected instead of the token found.
    Expected(String),
}

impl std::ops::Deref for Error {
    type Target = Details;

    fn deref(&self) -> &Details {
        &self.0
    }
}

impl std::ops::DerefMut for Error {
    fn deref_mut(&mut self) -> &mut Details {
        &mut self.0
    }
}

impl Error {
    #[cold]
    pub fn at(pos: u32, msg: impl Into<String>) -> Self {
        Self::new(Some(pos), msg.into())
    }

    /// An error about the program as a whole, such as a missing `main`.
    pub fn global(msg: impl Into<String>) -> Self {
        Self::new(None, msg.into())
    }

    #[cold]
    fn new(pos: Option<u32>, msg: String) -> Self {
        Error(Box::new(Details {
            pos,
            until: None,
            msg,
            notes: Vec::new(),
            question: None,
        }))
    }

    #[cold]
    pub fn ask(mut self, question: Question) -> Self {
        self.question = Some(question);
        self
    }

    /// Shows where the name was declared before.
    #[cold]
    pub fn previous(self, name: &str) -> Self {
        self.ask(Question::Previous(name.into()))
    }

    #[cold]
    pub fn until(mut self, end: u32) -> Self {
        self.until = Some(end);
        self
    }

    /// Formats the error as `file:line:col: error: msg`, followed by the
    /// source line and a mark under the offending part.
    pub fn render(&self, file: &str, src: &[u8]) -> String {
        let Some(pos) = self.pos else {
            return format!("{file}: error: {}\n", self.msg);
        };
        let excerpt = |pos: u32, until: Option<u32>, kind: &str, msg: &str| {
            let pos = (pos as usize).min(src.len());
            let start = src[..pos]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |i| i + 1);
            let line = src[start..].split(|&b| b == b'\n').next().unwrap();
            let number = src[..start].iter().filter(|&&b| b == b'\n').count() + 1;
            let len = until.map(|end| (end as usize).saturating_sub(pos));
            let text = Self::at_line(file, number, line, pos - start, len, kind, msg);
            (number, text)
        };
        let (number, mut out) = excerpt(pos, self.until, "error", &self.msg);
        for (pos, msg) in &self.notes {
            // The excerpt of the error already shows its own line.
            let (line, text) = excerpt(*pos, None, "note", msg);
            if line != number {
                out.push_str(&text);
            }
        }
        out
    }

    /// Marks `len` bytes of the line, or a token if that is not known.
    pub fn at_line(
        file: &str,
        line_no: usize,
        line: &[u8],
        offset: usize,
        len: Option<usize>,
        kind: &str,
        msg: &str,
    ) -> String {
        let col = offset + 1;
        let line = line.trim_ascii_end();
        let (before, rest) = line.split_at(offset.min(line.len()));
        let len = len.unwrap_or_else(|| token_len(rest)).min(rest.len());
        // A column of the terminal shows one character, not one byte. Tabs
        // are copied into the padding so the mark lines up whatever the
        // terminal's tab width is.
        let first = |b: &&u8| **b & 0xc0 != 0x80;
        let pad: String = before
            .iter()
            .filter(first)
            .map(|&b| if b == b'\t' { '\t' } else { ' ' })
            .collect();
        let tail = rest[..len].iter().filter(first).count().saturating_sub(1);
        let line = String::from_utf8_lossy(line);
        format!(
            "{file}:{line_no}:{col}: {kind}: {msg}\n{line_no:>5} | {line}\n{:>5} | {pad}^{}\n",
            "",
            "~".repeat(tail),
        )
    }
}

/// The length of the token at the start of the text.
pub fn token_len(text: &[u8]) -> usize {
    let word = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_' || *b >= 0x80;
    let length = |text: &[u8], test: &dyn Fn(&u8) -> bool| {
        text.iter().position(|b| !test(b)).unwrap_or(text.len())
    };
    match text {
        [] => 0,
        [quote @ (b'"' | b'\''), rest @ ..] => {
            let mut escaped = false;
            for (i, &b) in rest.iter().enumerate() {
                if b == *quote && !escaped {
                    return i + 2;
                }
                escaped = b == b'\\' && !escaped;
            }
            1
        }
        [b'0'..=b'9', ..] | [b'.', b'0'..=b'9', ..] => {
            let hex = text.starts_with(b"0x") || text.starts_with(b"0X");
            let digit = |b: &u8| word(b) || *b == b'.';
            let mut len = length(text, &digit);
            // The sign of an exponent.
            let exponent = match text[len - 1] {
                b'e' | b'E' => !hex,
                b'p' | b'P' => hex,
                _ => false,
            };
            if exponent && matches!(text.get(len), Some(b'+' | b'-')) {
                len += 1 + length(&text[len + 1..], &digit);
            }
            len
        }
        [first, ..] if word(first) => length(text, &word),
        _ => {
            const LONG: [&[u8]; 22] = [
                b"<<=", b">>=", b"...", b"->", b"++", b"--", b"<<", b">>", b"<=", b">=", b"==",
                b"!=", b"&&", b"||", b"+=", b"-=", b"*=", b"/=", b"%=", b"&=", b"|=", b"^=",
            ];
            LONG.iter()
                .find(|op| text.starts_with(op))
                .map_or(1, |op| op.len())
        }
    }
}

// Colours. Messages stay plain until they are printed, because the cache
// keeps warnings and a log can need them without escape sequences.

const AUTO: u8 = 0;
const ALWAYS: u8 = 1;
const NEVER: u8 = 2;
static COLOR: AtomicU8 = AtomicU8::new(AUTO);

/// Takes an option about how to show messages, or leaves it to the caller.
pub fn option(arg: &str) -> Result<bool, String> {
    let mode = match arg {
        "-fdiagnostics-color" | "-fdiagnostics-color=always" => ALWAYS,
        "-fdiagnostics-color=never" | "-fno-diagnostics-color" => NEVER,
        "-fdiagnostics-color=auto" => AUTO,
        _ if arg.starts_with("-fdiagnostics-color=") => {
            return Err(format!("expected auto, always or never in '{arg}'"));
        }
        _ => return Ok(false),
    };
    COLOR.store(mode, Ordering::Relaxed);
    Ok(true)
}

fn colorful() -> bool {
    match COLOR.load(Ordering::Relaxed) {
        ALWAYS => true,
        NEVER => false,
        _ => {
            let var = |name| std::env::var_os(name).unwrap_or_default();
            let term = var("TERM");
            std::io::stderr().is_terminal()
                && var("NO_COLOR").is_empty()
                && !term.is_empty()
                && term != "dumb"
        }
    }
}

/// Prints messages on stderr.
pub fn print(text: &str) {
    if colorful() {
        eprintln!("{}", colored(text));
    } else {
        eprintln!("{text}");
    }
}

fn colored(text: &str) -> String {
    const BOLD: &str = "\x1b[1m";
    const RESET: &str = "\x1b[m";
    let mut out = String::new();
    let mut color = "";
    for line in text.split_inclusive('\n') {
        let (line, end) = match line.strip_suffix('\n') {
            Some(line) => (line, "\n"),
            None => (line, ""),
        };
        // An excerpt: the source line, or the mark under it.
        let margin = line.split_once(" | ").filter(|(number, _)| {
            number.len() >= 5 && number.trim_start().bytes().all(|b| b.is_ascii_digit())
        });
        let header = [
            (": error: ", "\x1b[1;31m"),
            (": warning: ", "\x1b[1;35m"),
            (": note: ", "\x1b[1;36m"),
        ]
        .into_iter()
        .filter_map(|(kind, color)| Some((line.find(kind)?, kind, color)))
        .min();
        let _ = match (margin, header) {
            (Some((number, mark)), _) if number.trim().is_empty() => {
                let at = mark.find('^').unwrap_or(0);
                let (pad, mark) = mark.split_at(at);
                write!(out, "{number} | {pad}{color}{mark}{RESET}{end}")
            }
            (None, Some((at, kind, found))) => {
                color = found;
                let (place, msg) = (&line[..at + 1], &line[at + kind.len()..]);
                let kind = kind[2..].trim_end();
                write!(
                    out,
                    "{BOLD}{place}{RESET} {color}{kind}{RESET} {BOLD}{msg}{RESET}{end}"
                )
            }
            _ => write!(out, "{line}{end}"),
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens() {
        for (text, token) in [
            ("name2 = 1", "name2"),
            ("1.5e+3+x", "1.5e+3"),
            ("0xe+1", "0xe"),
            ("0x1p-3;", "0x1p-3"),
            (".5f)", ".5f"),
            ("\"a\\\"b\" c", "\"a\\\"b\""),
            ("'x", "'"),
            (">>= 1", ">>="),
            ("->x", "->"),
            ("(a)", "("),
            ("", ""),
        ] {
            assert_eq!(token_len(text.as_bytes()), token.len(), "{text}");
        }
    }

    #[test]
    fn marks_count_characters() {
        let line = "\t\"λ\" + naïve;".as_bytes();
        let text = Error::at_line("a.c", 7, line, 8, None, "error", "no");
        assert_eq!(
            text,
            "a.c:7:9: error: no\n    7 | \t\"λ\" + naïve;\n      | \t      ^~~~~\n"
        );
        let text = Error::at_line("a.c", 7, line, 1, Some(13), "error", "no");
        assert!(text.ends_with("| \t^~~~~~~~~~~\n"), "{text}");
        // Past the end, as for a missing token.
        let text = Error::at_line("a.c", 7, b"x\r", 9, None, "error", "no");
        assert!(text.ends_with("    7 | x\n      |  ^\n"), "{text}");
    }

    #[test]
    fn colors_leave_the_text_alone() {
        let plain = "a.c:1:2: error: bad: note: this\n    1 | x: error: y\n      |  ^~\n\
                     b.c:3: warning: end";
        let text = colored(plain);
        assert!(text.starts_with("\x1b[1ma.c:1:2:\x1b[m \x1b[1;31merror:\x1b[m \x1b[1mbad"));
        assert!(text.contains("\n    1 | x: error: y\n"));
        assert!(text.contains("      |  \x1b[1;31m^~\x1b[m\n"));
        let mut bare = text;
        for code in ["\x1b[1m", "\x1b[m", "\x1b[1;31m", "\x1b[1;35m"] {
            bare = bare.replace(code, "");
        }
        assert_eq!(bare, plain);
    }
}
