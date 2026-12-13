//! Import scalar typedefs and external declarations from installed headers.
//! Skip implementation details outside our grammar as whole declarations;
//! never guess the ABI of an unknown type. -E bypasses this filter.

use super::{Token, is_ident};
use std::collections::HashSet;
use std::rc::Rc;

#[derive(Default)]
pub(super) struct Declarations {
    current: Vec<Token>,
    braces: usize,
    aliases: HashSet<Rc<str>>,
}

impl Declarations {
    pub fn feed(&mut self, tokens: Vec<Token>, out: &mut Vec<Token>) {
        for token in tokens {
            match token.text.as_ref() {
                "{" => self.braces += 1,
                "}" => {
                    self.braces = self.braces.saturating_sub(1);
                    if self.braces == 0 && self.current.iter().any(|t| t.text.as_ref() == "(") {
                        self.current.clear();
                        continue;
                    }
                }
                ";" if self.braces == 0 => {
                    let start = out.len();
                    if self.import(out).is_some() {
                        out.push(token);
                    } else {
                        out.truncate(start);
                    }
                    self.current.clear();
                    continue;
                }
                _ => {}
            }
            self.current.push(token);
        }
    }

    fn scalar(&self, text: &str) -> bool {
        matches!(
            text,
            "void"
                | "int"
                | "char"
                | "signed"
                | "unsigned"
                | "short"
                | "long"
                | "float"
                | "double"
                | "_Bool"
                | "__builtin_va_list"
        ) || self.aliases.contains(text)
    }

    fn import(&mut self, out: &mut Vec<Token>) -> Option<()> {
        let decl = match self.current.as_slice() {
            [t, rest @ ..] if t.text.as_ref() == "__extension__" => rest,
            tokens => tokens,
        };
        let (first, rest) = decl.split_first()?;
        if first.text.as_ref() == "typedef" {
            let (name, body) = rest.split_last()?;
            if !is_ident(&name.text) || body.is_empty() {
                return None;
            }
            let opaque =
                matches!(body,[tag,id] if tag.text.as_ref()=="struct" && is_ident(&id.text));
            if !opaque
                && !body
                    .iter()
                    .all(|t| self.scalar(&t.text) || t.text.as_ref() == "*")
            {
                return None;
            }
            if body.iter().any(|t| t.text.as_ref() == "long")
                && body.iter().any(|t| t.text.as_ref() == "double")
            {
                return None;
            }
            self.aliases.insert(name.text.clone());
            out.extend_from_slice(decl);
            return Some(());
        }
        if first.text.as_ref() != "extern" {
            return None;
        }
        out.push(first.clone());
        let mut input = rest.iter();
        let mut params = false;
        let mut depth = 0;
        while let Some(t) = input.next() {
            match t.text.as_ref() {
                "__attribute__" | "__attribute" => {
                    if input.next()?.text.as_ref() != "(" {
                        return None;
                    }
                    let mut nesting = 1;
                    while nesting != 0 {
                        match input.next()?.text.as_ref() {
                            "(" => nesting += 1,
                            ")" => nesting -= 1,
                            _ => {}
                        }
                    }
                }
                "const" | "restrict" | "__restrict" | "__restrict__" => {}
                "double" if out.last()?.text.as_ref() == "long" => return None,
                "*" | "," | "..." => out.push(t.clone()),
                s if self.scalar(s) => out.push(t.clone()),
                "(" if !params && depth == 0 => {
                    params = true;
                    depth = 1;
                    out.push(t.clone());
                }
                ")" if depth == 1 => {
                    depth = 0;
                    out.push(t.clone());
                }
                s if is_ident(s)
                    && (self.scalar(&out.last()?.text) || out.last()?.text.as_ref() == "*") =>
                {
                    out.push(t.clone())
                }
                _ => return None,
            }
        }
        (depth == 0).then_some(())
    }
}
