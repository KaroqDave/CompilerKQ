//! Compile errors and how they are shown to the user.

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
    pub msg: String,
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
        Error(Box::new(Details {
            pos: Some(pos),
            msg: msg.into(),
        }))
    }

    /// An error about the program as a whole, such as a missing `main`.
    pub fn global(msg: impl Into<String>) -> Self {
        Error(Box::new(Details {
            pos: None,
            msg: msg.into(),
        }))
    }

    /// Formats the error as `file:line:col: error: msg`, followed by the
    /// source line and a caret under the offending column.
    pub fn render(&self, file: &str, src: &[u8]) -> String {
        let Some(pos) = self.pos else {
            return format!("{file}: error: {}\n", self.msg);
        };
        let pos = (pos as usize).min(src.len());
        let line_start = src[..pos]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        let line_end = src[pos..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(src.len(), |i| pos + i);
        let line_no = src[..line_start].iter().filter(|&&b| b == b'\n').count() + 1;
        Self::at_line(
            file,
            line_no,
            &src[line_start..line_end],
            pos - line_start,
            "error",
            &self.msg,
        )
    }

    pub fn at_line(
        file: &str,
        line_no: usize,
        line: &[u8],
        offset: usize,
        kind: &str,
        msg: &str,
    ) -> String {
        let col = offset + 1;
        // Tabs are copied into the padding so the caret lines up whatever the
        // terminal's tab width is.
        let pad: String = line[..offset.min(line.len())]
            .iter()
            .map(|&b| if b == b'\t' { '\t' } else { ' ' })
            .collect();

        let line = String::from_utf8_lossy(line);
        let line = line.trim_end_matches('\r');
        format!(
            "{file}:{line_no}:{col}: {kind}: {msg}\n{line_no:>5} | {line}\n{blank:>5} | {pad}^\n",
            blank = "",
        )
    }
}
