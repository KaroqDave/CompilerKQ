//! GNU Make dependencies for one -c compilation.
use crate::hash::HashSet;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Dependencies {
    pub enabled: bool,
    pub phony: bool,
    pub file: Option<PathBuf>,
    targets: Vec<String>,
    quoted: Vec<String>,
}

impl Dependencies {
    pub fn has_options(&self) -> bool {
        self.phony || self.needs_one_source()
    }

    /// Whether a second source would overwrite or misname the first rule.
    pub fn needs_one_source(&self) -> bool {
        self.file.is_some() || !self.targets.is_empty() || !self.quoted.is_empty()
    }

    pub fn target(&mut self, value: &str, quoted: bool) -> Result<(), String> {
        if value.contains(['\n', '\r']) {
            return Err("invalid dependency target".into());
        }
        if quoted {
            let mut target = String::new();
            quote(&mut target, value)?;
            self.quoted.push(target);
        } else {
            self.targets.push(value.to_owned());
        }

        Ok(())
    }

    pub fn output(&self, object: &Path) -> PathBuf {
        self.file
            .clone()
            .unwrap_or_else(|| object.with_extension("d"))
    }

    pub fn render(
        &self,
        object: &Path,
        source: &str,
        headers: &[PathBuf],
    ) -> Result<Vec<u8>, String> {
        // gcc lists raw -MT targets before quoted -MQ targets.
        let mut text = String::new();
        for target in self.targets.iter().chain(&self.quoted) {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(target);
        }
        if text.is_empty() {
            quote(&mut text, &object.to_string_lossy())?;
        }
        text.push_str(": ");
        quote(&mut text, source)?;
        let mut seen = HashSet::default();
        let mut phony = String::new();
        for path in headers {
            if path == Path::new(source) || !seen.insert(path) {
                continue;
            }
            text.push(' ');
            let start = text.len();
            quote(&mut text, &path.to_string_lossy())?;
            if self.phony {
                phony.push_str(&text[start..]);
                phony.push_str(":\n");
            }
        }
        text.push('\n');
        text.push_str(&phony);
        Ok(text.into_bytes())
    }
}

// Double dollars, and double preceding backslashes before escaping
// whitespace. Reject names that would introduce additional Make rules.
fn quote(out: &mut String, word: &str) -> Result<(), String> {
    let mut slashes = 0;
    for c in word.chars() {
        match c {
            '$' => out.push('$'),
            '#' => out.push('\\'),
            ' ' | '\t' => out.extend(std::iter::repeat_n('\\', slashes + 1)),
            '\r' | '\n' | ':' | ';' | '|' | '%' | '*' | '?' | '[' | ']' => {
                return Err(format!("unsupported Make filename '{word}'"));
            }
            _ => {}
        }
        out.push(c);
        slashes = if c == '\\' { slashes + 1 } else { 0 };
    }
    if slashes > 0 {
        return Err(format!("unsupported Make filename '{word}'"));
    }
    Ok(())
}
