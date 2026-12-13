//! Compile errors and how they are shown to the user.

/// A compile error, optionally tied to a byte offset in the source file.
#[derive(Debug)]
pub struct Error {
    pub pos: Option<u32>,
    pub msg: String,
}

impl Error {
    pub fn at(pos: u32, msg: impl Into<String>) -> Self {
        Error {
            pos: Some(pos),
            msg: msg.into(),
        }
    }

    /// An error about the program as a whole, such as a missing `main`.
    pub fn global(msg: impl Into<String>) -> Self {
        Error {
            pos: None,
            msg: msg.into(),
        }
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
        let col = pos - line_start + 1;

        let line = String::from_utf8_lossy(&src[line_start..line_end]);
        let line = line.trim_end_matches('\r');
        // Tabs are copied into the padding so the caret lines up whatever the
        // terminal's tab width is.
        let pad: String = src[line_start..pos]
            .iter()
            .map(|&b| if b == b'\t' { '\t' } else { ' ' })
            .collect();

        format!(
            "{file}:{line_no}:{col}: error: {msg}\n{line_no:>5} | {line}\n{blank:>5} | {pad}^\n",
            msg = self.msg,
            blank = "",
        )
    }
}
