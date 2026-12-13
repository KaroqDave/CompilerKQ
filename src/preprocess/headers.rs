//! Installed headers contain declarations in parts of C the language parser
//! cannot handle yet. Import only ABI-representable external declarations;
//! unsupported signatures never introduce a callable name. -E bypasses this
//! filter, as do all project headers, including those found through -I.

use super::{Token, is_ident};

#[derive(Default)]
pub(super) struct Declarations {
    current: Vec<Token>,
    braces: usize,
    pub file_tag: Option<Token>,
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
                    let decl = &self.current;
                    if decl.len() == 4
                        && decl[0].text.as_ref() == "typedef"
                        && decl[1].text.as_ref() == "struct"
                        && decl[3].text.as_ref() == "FILE"
                    {
                        self.file_tag = Some(decl[2].clone());
                    }
                    if decl.first().is_some_and(|t| t.text.as_ref() == "extern") {
                        let start = out.len();
                        if self.external(out).is_some() {
                            out.push(token);
                        } else {
                            out.truncate(start);
                        }
                    }
                    self.current.clear();
                    continue;
                }
                _ => {}
            }
            self.current.push(token);
        }
    }

    fn external(&self, out: &mut Vec<Token>) -> Option<()> {
        let mut input = self.current.iter().peekable();
        out.push(input.next()?.clone());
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
                "const" | "restrict" | "__restrict" | "__restrict__" if params => {}
                "FILE" => {
                    let tag = self.file_tag.as_ref()?;
                    if input.peek()?.text.as_ref() != "*" {
                        return None;
                    }
                    out.push(Token::new("struct", true, t.loc));
                    out.push(Token::new(tag.text.clone(), true, t.loc));
                }
                "int" | "char" | "*" | "," | "..." => out.push(t.clone()),
                "void" if params && input.peek()?.text.as_ref() == ")" => out.push(t.clone()),
                "(" if !params && depth == 0 => {
                    params = true;
                    depth = 1;
                    out.push(t.clone());
                }
                ")" if depth == 1 => {
                    depth = 0;
                    out.push(t.clone());
                }
                s if is_ident(s) && matches!(out.last()?.text.as_ref(), "int" | "char" | "*") => {
                    out.push(t.clone())
                }
                _ => return None,
            }
        }
        if depth != 0 {
            return None;
        }
        Some(())
    }
}
