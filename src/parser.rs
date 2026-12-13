//! Recursive-descent parser. The grammar so far:
//!
//! ```text
//! program  := function*
//! function := "int" identifier "(" "void"? ")" "{" stmt* "}"
//! stmt     := "return" expr ";"
//! expr     := integer-constant
//! ```

use crate::diag::Error;
use crate::lexer::{Lexer, Token, TokenKind};

pub struct Program<'a> {
    pub funcs: Vec<Func<'a>>,
}

pub struct Func<'a> {
    pub name: &'a str,
    /// Where the name is in the source, for error messages.
    pub name_pos: u32,
    pub body: Vec<Stmt>,
}

pub enum Stmt {
    Return(Expr),
}

pub enum Expr {
    Int(u64),
}

pub fn parse(src: &[u8]) -> Result<Program<'_>, Error> {
    let mut lexer = Lexer::new(src);
    let tok = lexer.next_token()?;
    let mut parser = Parser { src, lexer, tok };

    let mut funcs = Vec::new();
    while parser.tok.kind != TokenKind::Eof {
        funcs.push(parser.function()?);
    }
    Ok(Program { funcs })
}

struct Parser<'a> {
    src: &'a [u8],
    lexer: Lexer<'a>,
    /// The token being looked at; not consumed yet.
    tok: Token,
}

impl<'a> Parser<'a> {
    fn function(&mut self) -> Result<Func<'a>, Error> {
        self.expect(TokenKind::KwInt, "'int'")?;
        let name_tok = self.expect(TokenKind::Ident, "a function name")?;
        self.expect(TokenKind::LParen, "'('")?;
        self.eat(TokenKind::KwVoid)?;
        self.expect(TokenKind::RParen, "')'")?;
        self.expect(TokenKind::LBrace, "'{'")?;

        let mut body = Vec::new();
        while !self.eat(TokenKind::RBrace)? {
            if self.tok.kind == TokenKind::Eof {
                self.expect(TokenKind::RBrace, "'}'")?;
            }
            body.push(self.stmt()?);
        }
        Ok(Func {
            name: self.text(name_tok),
            name_pos: name_tok.start,
            body,
        })
    }

    fn stmt(&mut self) -> Result<Stmt, Error> {
        self.expect(TokenKind::KwReturn, "a statement")?;
        let value = self.expr()?;
        self.expect(TokenKind::Semi, "';'")?;
        Ok(Stmt::Return(value))
    }

    fn expr(&mut self) -> Result<Expr, Error> {
        let tok = self.expect(TokenKind::Int, "an expression")?;
        let value = int_value(self.text(tok)).map_err(|msg| Error::at(tok.start, msg))?;
        Ok(Expr::Int(value))
    }

    /// Consumes the current token and returns it.
    fn bump(&mut self) -> Result<Token, Error> {
        let tok = self.tok;
        self.tok = self.lexer.next_token()?;
        Ok(tok)
    }

    /// Consumes the current token if it is of `kind`.
    fn eat(&mut self, kind: TokenKind) -> Result<bool, Error> {
        if self.tok.kind != kind {
            return Ok(false);
        }
        self.bump()?;
        Ok(true)
    }

    fn expect(&mut self, kind: TokenKind, what: &str) -> Result<Token, Error> {
        if self.tok.kind == kind {
            return self.bump();
        }
        let found = match self.tok.kind {
            TokenKind::Eof => "end of file".to_string(),
            _ => format!("'{}'", self.text(self.tok)),
        };
        Err(Error::at(
            self.tok.start,
            format!("expected {what}, found {found}"),
        ))
    }

    fn text(&self, tok: Token) -> &'a str {
        let bytes = &self.src[tok.start as usize..][..tok.len as usize];
        // The lexer only builds tokens out of ASCII bytes.
        std::str::from_utf8(bytes).expect("token text is ASCII")
    }
}

/// Converts the text of an integer constant such as `42`, `0x2A`, `052` or
/// `42UL` to its value. The suffix is checked but has no effect yet, as
/// everything is an `int` for now.
fn int_value(text: &str) -> Result<u64, String> {
    let body = text.trim_end_matches(['u', 'U', 'l', 'L']);
    let suffix = &text[body.len()..];
    let suffix_ok = matches!(
        suffix.to_ascii_lowercase().as_str(),
        "" | "u" | "l" | "ul" | "lu" | "ll" | "ull" | "llu"
    ) && !suffix.contains("lL")
        && !suffix.contains("Ll");
    if !suffix_ok {
        return Err(format!("invalid suffix '{suffix}' on integer constant"));
    }

    let (radix, digits) = if let Some(hex) = body.strip_prefix("0x").or(body.strip_prefix("0X")) {
        (16, hex)
    } else if body.len() > 1 && body.starts_with('0') {
        (8, &body[1..])
    } else {
        (10, body)
    };

    use std::num::IntErrorKind;
    u64::from_str_radix(digits, radix).map_err(|e| match e.kind() {
        IntErrorKind::PosOverflow => "integer constant is too large".to_string(),
        _ => {
            let kind = match radix {
                16 => "hexadecimal",
                8 => "octal",
                _ => "decimal",
            };
            format!("invalid {kind} integer constant '{text}'")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::int_value;

    #[test]
    fn int_constants() {
        assert_eq!(int_value("0"), Ok(0));
        assert_eq!(int_value("42"), Ok(42));
        assert_eq!(int_value("0x2A"), Ok(42));
        assert_eq!(int_value("0X2a"), Ok(42));
        assert_eq!(int_value("052"), Ok(42));
        assert_eq!(int_value("42u"), Ok(42));
        assert_eq!(int_value("42ULL"), Ok(42));
        assert_eq!(int_value("18446744073709551615"), Ok(u64::MAX));

        assert!(int_value("18446744073709551616").is_err());
        assert!(int_value("09").is_err());
        assert!(int_value("0x").is_err());
        assert!(int_value("12ab").is_err());
        assert!(int_value("1_000").is_err());
        assert!(int_value("42lL").is_err());
        assert!(int_value("42uu").is_err());
    }
}
