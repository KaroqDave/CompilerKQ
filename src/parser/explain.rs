//! Add what the parser knows to an error that will be shown.

use super::*;
use crate::diag::Question;
use crate::lexer::KEYWORDS;

impl<'a> Parser<'a, '_> {
    /// Only for an error that ends the compilation.
    #[cold]
    pub fn explain(&self, mut error: Error) -> Error {
        // Comments before the next token are not part of the range.
        let last = error.until.and_then(|end| self.lexer.end_before(end));
        error.until = last.map(|at| at + 1);
        let (Some(question), Some(pos)) = (error.question.take(), error.pos) else {
            return error;
        };
        let question = match &question {
            Question::Expected(what)
                if matches!(what.as_str(), "a function" | "a type" | "a parameter type")
                    && (self.tok.kind, self.tok.start) == (TokenKind::Ident, pos) =>
            {
                Question::Type(self.text(self.tok).into())
            }
            _ => question,
        };
        let note = match &question {
            Question::Variable(name) | Question::Function(name) | Question::Type(name) => {
                if let Some(header) = header(name) {
                    error.msg += &format!(". Include <{header}> to declare it");
                } else if let Some(other) = similar(name, self.names_for(&question)) {
                    error.msg += &format!("; did you mean '{other}'?");
                }
                None
            }
            Question::Member(name, ty) => {
                let mut names = HashSet::default();
                let _ = self.types.add_member_names(*ty, &mut names, pos);
                if let Some(other) = similar(name, names.into_iter()) {
                    error.msg += &format!("; did you mean '{other}'?");
                }
                None
            }
            Question::Previous(name) => self
                .previous(name, pos)
                .map(|at| (at, format!("'{name}' was declared here"))),
            Question::PreviousTag(ty) => {
                let tag = self.tags.iter().rev().find(|tag| tag.1 == *ty);
                tag.and_then(|tag| self.lexer.offset(tag.0))
                    .map(|at| (at, "the first declaration is here".into()))
            }
            Question::Expected(what) => {
                let opening = match what.as_str() {
                    "';'" => {
                        let last = self.lexer.end_before(pos);
                        let note = last.map(|at| (at, "the ';' is missing after this".into()));
                        error.notes.extend(note);
                        return error;
                    }
                    "')'" => '(',
                    "']'" => '[',
                    "'}'" => '{',
                    _ => return error,
                };
                self.lexer
                    .opening(pos, opening as u8)
                    .map(|at| (at, format!("this '{opening}' is still open")))
            }
        };
        error.notes.extend(note);
        error
    }

    // Names are slices of the source, so they tell where they come from.
    fn previous(&self, name: &str, pos: u32) -> Option<u32> {
        let local = self.locals.iter().rev().map(|l| l.name);
        let global = self.globals.get_key_value(name).map(|(&name, _)| name);
        let function = self.func_ids.get_key_value(name).map(|(&name, _)| name);
        local
            .filter(|&other| other == name)
            .chain(self.names.find(name))
            .chain(global)
            .chain(function)
            .filter_map(|name| self.lexer.offset(name))
            .chain(self.labels.get(name).map(|label| label.pos))
            .find(|&at| at < pos)
    }

    fn names_for(&self, question: &Question) -> impl Iterator<Item = &str> {
        let types = matches!(question, Question::Type(_));
        let locals = self.locals.iter().map(|l| l.name);
        let globals = self.globals.keys().copied();
        let functions = self.func_ids.keys().copied();
        locals
            .chain(globals)
            .chain(functions)
            .filter(move |_| !types)
            .chain(self.names.similar(types))
            .chain(KEYWORDS.iter().copied())
    }
}

/// The closest name that is likely meant, whatever the order they come in.
fn similar<'n>(name: &str, others: impl Iterator<Item = &'n str>) -> Option<&'n str> {
    // Internal names of the system headers are no help.
    let reserved = |name: &str| name.starts_with("__");
    others
        .filter(|other| *other != name && (reserved(name) || !reserved(other)))
        .filter_map(|other| {
            let longest = name.len().max(other.len());
            let limit = if longest < 3 { 0 } else { (longest / 3).max(1) };
            // Names differ at least as much as their lengths.
            if name.len().abs_diff(other.len()) > limit {
                return None;
            }
            let distance = distance(name.as_bytes(), other.as_bytes());
            (distance <= limit).then_some((distance, other))
        })
        .min()
        .map(|(_, other)| other)
}

/// How many letters to insert, delete, replace or swap with the next one.
fn distance(a: &[u8], b: &[u8]) -> usize {
    let mut before = vec![0; b.len() + 1];
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let same = a[i - 1].eq_ignore_ascii_case(&b[j - 1]);
            let mut best = (last[j - 1] + usize::from(!same))
                .min(last[j] + 1)
                .min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(before[j - 2] + 1);
            }
            row.push(best);
        }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()]
}

/// Common names that need a header.
fn header(name: &str) -> Option<&'static str> {
    Some(match name {
        "NULL" | "size_t" | "ptrdiff_t" => "stddef.h",
        "bool" | "true" | "false" => "stdbool.h",
        "int8_t" | "int16_t" | "int32_t" | "int64_t" | "uint8_t" | "uint16_t" | "uint32_t"
        | "uint64_t" | "intptr_t" | "uintptr_t" | "INT64_MAX" | "UINT64_MAX" | "SIZE_MAX" => {
            "stdint.h"
        }
        "FILE" | "stdin" | "stdout" | "stderr" | "EOF" | "printf" | "fprintf" | "sprintf"
        | "snprintf" | "puts" | "putchar" | "getchar" | "fopen" | "fclose" | "fgets" | "fputs"
        | "fread" | "fwrite" | "scanf" | "sscanf" | "perror" => "stdio.h",
        "malloc" | "calloc" | "realloc" | "free" | "exit" | "abort" | "atoi" | "strtol"
        | "qsort" | "getenv" | "EXIT_SUCCESS" | "EXIT_FAILURE" => "stdlib.h",
        "memcpy" | "memmove" | "memset" | "memcmp" | "strlen" | "strcmp" | "strncmp" | "strcpy"
        | "strncpy" | "strcat" | "strchr" | "strrchr" | "strstr" | "strerror" => "string.h",
        "INT_MAX" | "INT_MIN" | "UINT_MAX" | "LONG_MAX" | "LONG_MIN" | "CHAR_BIT" => "limits.h",
        "isdigit" | "isalpha" | "isalnum" | "isspace" | "toupper" | "tolower" => "ctype.h",
        "va_list" | "va_start" | "va_arg" | "va_end" => "stdarg.h",
        "errno" => "errno.h",
        "assert" => "assert.h",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_are_close_and_do_not_depend_on_the_order() {
        assert_eq!(distance(b"retrun", b"return"), 1);
        assert_eq!(distance(b"kitten", b"sitting"), 3);
        assert_eq!(distance(b"", b"abc"), 3);
        let names = ["count", "counts", "amount", "__coun", "x", "y"];
        for names in [names.to_vec(), names.iter().rev().copied().collect()] {
            let find = |name| similar(name, names.iter().copied());
            assert_eq!(find("cuont"), Some("count"));
            assert_eq!(find("coun"), Some("count"));
            assert_eq!(find("z"), None);
            assert_eq!(find("total"), None);
        }
    }
}
