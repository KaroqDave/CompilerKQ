//! Show errors and warnings about expanded tokens at their source.

use super::{Loc, Preprocessor};
use crate::diag::{Error, token_len};

/// Expanded text and the offset of each piece.
type Chunks<'a> = [(u32, &'a [u8])];

fn text_at<'a>(chunks: &Chunks<'a>, pos: u32) -> &'a [u8] {
    let i = chunks.partition_point(|&(base, _)| base <= pos);
    let Some(&(base, bytes)) = i.checked_sub(1).and_then(|i| chunks.get(i)) else {
        return &[];
    };
    bytes.get((pos - base) as usize..).unwrap_or_default()
}

/// Every definition of a macro in the first `files` sources.
#[derive(Default)]
pub(super) struct Places {
    files: usize,
    found: Vec<Loc>,
}

/// What to mark for a range of tokens.
struct Place {
    loc: Loc,
    len: usize,
    /// The macro that the token came from, if it is not in the source.
    name: Option<String>,
}

impl Preprocessor<'_> {
    fn place(&self, pos: u32, chunks: &Chunks) -> Option<Place> {
        let origins = &self.output.locations;
        let i = origins.partition_point(|&(start, _)| start <= pos);
        let (start, loc) = origins[i.checked_sub(1)?];
        let written = |loc: Loc| {
            let line = self.line(loc).as_bytes();
            line.get(loc.column as usize - 1..).unwrap_or_default()
        };
        // All tokens that a macro produces are located where it was called.
        // A token that is in the source can share the entry of one that is
        // not, as both do in `f(M+1)`. Measure tokens in the source, because
        // nothing separates two words in the stream.
        let mut hidden = None;
        let mut at = start;
        while at <= pos {
            let mut place = loc;
            place.column = loc.column.saturating_add(at - start);
            let source = written(place);
            let len = token_len(source);
            if len == 0 {
                break;
            }
            let next = at + len as u32;
            // A directive that failed has no text in the stream.
            let text = text_at(chunks, at);
            if !text.is_empty() && !text.starts_with(&source[..len]) {
                hidden = hidden.or(Some((place, &source[..len])));
            } else if next > pos {
                place.column += pos - at;
                return Some(Place {
                    loc: place,
                    len: token_len(written(place)),
                    name: None,
                });
            } else {
                hidden = None;
            }
            at = next;
        }
        let (loc, source) = hidden.unwrap_or((loc, b""));
        let word = source
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_');
        let name = String::from_utf8_lossy(source).into_owned();
        Some(Place {
            loc,
            len: source.len(),
            name: (word && !name.is_empty()).then_some(name),
        })
    }

    /// One message about the tokens from `pos` up to `until`, and a note if
    /// they are hidden in a macro.
    pub(super) fn report(
        &self,
        pos: u32,
        until: Option<u32>,
        kind: &str,
        msg: &str,
        chunks: &Chunks,
    ) -> Option<String> {
        let Place { loc, mut len, name } = self.place(pos, chunks)?;
        let last = until
            .filter(|&end| end > pos)
            .and_then(|end| self.place(end - 1, chunks));
        if let Some(last) = last {
            // The last byte of a token in the source, or a whole macro name.
            let end = last.loc.column as usize + if last.name.is_some() { last.len } else { 1 };
            if (last.loc.file, last.loc.line) == (loc.file, loc.line) {
                len = len.max(end.saturating_sub(loc.column as usize));
            } else if last.loc.file == loc.file && last.loc.line > loc.line {
                len = usize::MAX;
            }
        }
        let mut out = self.diagnostic(loc, Some(len), kind, msg);
        if let Some((name, at)) = name.and_then(|n| self.definition(&n, loc).map(|at| (n, at))) {
            let msg = format!("this is the definition of macro '{name}'");
            out.push_str(&self.diagnostic(at, None, "note", &msg));
        }
        Some(out)
    }

    pub(super) fn render(&self, error: &Error, chunks: &Chunks) -> String {
        let report = |pos, until, kind, msg| self.report(pos, until, kind, msg, chunks);
        let first = error
            .pos
            .and_then(|pos| Some((pos, report(pos, error.until, "error", &error.msg)?)));
        let Some((pos, mut out)) = first else {
            return error.render(
                &self.files[0].name,
                self.files[0].contents.text().as_bytes(),
            );
        };
        let line = |pos| self.locate(pos).map(|loc| (loc.file, loc.line));
        for (at, msg) in &error.notes {
            // The excerpt of the error already shows its own line.
            if line(*at) != line(pos) {
                out.extend(report(*at, None, "note", msg));
            }
        }
        self.add_redefinition(self.locate(pos), &error.msg, &mut out);
        out
    }

    pub(super) fn failure(&self, loc: Loc, msg: &str) -> String {
        let mut out = self.diagnostic(loc, None, "error", msg);
        self.add_redefinition(Some(loc), msg, &mut out);
        out
    }

    fn add_redefinition(&self, loc: Option<Loc>, msg: &str, out: &mut String) {
        let name = msg.strip_prefix("redefinition of macro '");
        if let (Some(loc), Some(name)) = (loc, name.and_then(|n| n.strip_suffix('\''))) {
            if let Some(at) = self.definition(name, loc) {
                out.push_str(&self.diagnostic(at, None, "note", "the first definition is here"));
            }
        }
    }

    /// Where the sources define a macro. Definitions do not keep their
    /// place, so this is only known if there is just one besides `other`.
    fn definition(&self, name: &str, other: Loc) -> Option<Loc> {
        let mut places = self.macro_places.borrow_mut();
        if !places.contains_key(name) {
            places.insert(name.to_owned(), Places::default());
        }
        let places = places.get_mut(name).unwrap();
        // The parser reports while more files can still follow.
        self.find_definitions(name, places);
        let mut found: Option<Loc> = None;
        for &loc in &places.found {
            if (loc.file, loc.line) == (other.file, other.line) {
                continue;
            }
            // A header can be read twice.
            let file = |loc: Loc| &self.files[loc.file as usize].name;
            if found.is_some_and(|old| old.line != loc.line || file(old) != file(loc)) {
                return None;
            }
            found = Some(loc);
        }
        found
    }

    fn find_definitions(&self, name: &str, places: &mut Places) {
        let first = std::mem::replace(&mut places.files, self.files.len());
        for (file, source) in self.files.iter().enumerate().skip(first) {
            let text = source.contents.text();
            // Most files do not mention the name.
            if !text.contains(name) {
                continue;
            }
            for (i, line) in text.split('\n').enumerate() {
                let Some(rest) = line.trim_start().strip_prefix('#') else {
                    continue;
                };
                let Some(rest) = rest.trim_start().strip_prefix("define") else {
                    continue;
                };
                let word = rest.trim_start();
                if rest.len() == word.len()
                    || !word.starts_with(name)
                    || token_len(word.as_bytes()) != name.len()
                {
                    continue;
                }
                places.found.push(Loc {
                    file: file as u32,
                    line: i as u32 + 1,
                    column: (line.len() - word.len()) as u32 + 1,
                });
            }
        }
    }
}
