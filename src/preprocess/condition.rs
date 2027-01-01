//! Integer constant expressions in #if and #elif. Even a skipped operand
//! must be parsed: its type participates in the conversions for `?:`.

use super::macros::Macros;
use super::{Builtins, Failure, Loc, Token, TokenKind, is_ident};
use crate::{lexer, parser};
use std::borrow::Borrow;

/// Whether a search finds the header that these tokens name.
pub(super) type Include<'a> = dyn Fn(&[Token], Loc) -> Result<bool, Failure> + 'a;

pub(super) fn evaluate(
    mut tokens: Vec<Token>,
    macros: &Macros,
    builtins: &Builtins<'_>,
    loc: Loc,
    include: &Include<'_>,
) -> Result<bool, Failure> {
    let end = tokens.last().map_or(loc, |last| Loc {
        column: last.loc.column.saturating_add(last.text.len() as u32),
        ..last.loc
    });
    replace_defined(&mut tokens, macros, end)?;
    let tokens = macros.expand_condition(tokens, builtins, |operator, next| {
        if operator.text.as_bytes() == b"defined" {
            return Ok(macros.defined(&operand(next, end)?.text));
        }
        let open = next();
        if open.as_ref().is_none_or(|t| t.kind != TokenKind::LParen) {
            return Err(expected("'(' after '__has_include'", open.as_ref(), end));
        }
        let mut name = Vec::new();
        loop {
            match next() {
                Some(t) if t.kind == TokenKind::RParen => break,
                Some(t) => name.push(t),
                None => return Err(Failure::at(operator.loc, "unterminated __has_include")),
            }
        }
        include(&macros.expand(name, builtins)?, operator.loc)
    })?;
    let mut input = Input { rest: &tokens, end };
    let value = input.expr(1, true, 0)?;
    if let Some(extra) = input.rest.first() {
        return Err(Failure::at(
            extra.loc,
            format!("unexpected '{}' after #if expression", extra.text),
        ));
    }
    Ok(value.bits != 0)
}

// The operand of defined is a macro name, not its expansion. Compact the
// token list in one pass so many defined tests don't keep moving the tail.
fn replace_defined(tokens: &mut Vec<Token>, macros: &Macros, end: Loc) -> Result<(), Failure> {
    let mut read = 0;
    let mut write = 0;
    while read < tokens.len() {
        let start = read;
        read += 1;
        if tokens[start].text.as_bytes() == b"defined" {
            let mut rest = tokens[read..].iter();
            let name = operand(&mut || rest.next(), end)?;
            read = tokens.len() - rest.len();
            let value = if macros.defined(&name.text) { "1" } else { "0" };
            tokens[start].kind = TokenKind::Number;
            tokens[start].text = value.into();
        }
        if write != start {
            tokens.swap(write, start);
        }
        write += 1;
    }
    tokens.truncate(write);
    Ok(())
}

/// The name after defined, with or without parentheses.
fn operand<T: Borrow<Token>>(
    next: &mut (impl FnMut() -> Option<T> + ?Sized),
    end: Loc,
) -> Result<T, Failure> {
    let is = |t: &Option<T>, kind| t.as_ref().is_some_and(|t| t.borrow().kind == kind);
    let fail = |what, t: Option<T>| Err(expected(what, t.as_ref().map(T::borrow), end));
    let mut name = next();
    let paren = is(&name, TokenKind::LParen);
    if paren {
        name = next();
    }
    if !is(&name, TokenKind::Ident) {
        return fail("a macro name after 'defined'", name);
    }
    if paren {
        let close = next();
        if !is(&close, TokenKind::RParen) {
            return fail("')' after the macro name", close);
        }
    }
    Ok(name.unwrap())
}

fn expected(what: &str, found: Option<&Token>, end: Loc) -> Failure {
    match found {
        Some(tok) => Failure::at(tok.loc, format!("expected {what}, found '{}'", tok.text)),
        None => Failure::at(end, format!("expected {what}, found end of directive")),
    }
}

struct Input<'a> {
    rest: &'a [Token],
    end: Loc,
}

impl Input<'_> {
    fn expected(&self, what: &str) -> Failure {
        expected(what, self.rest.first(), self.end)
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        if self.rest.first().is_some_and(|tok| tok.kind == kind) {
            self.rest = &self.rest[1..];
            true
        } else {
            false
        }
    }

    fn expr(&mut self, min_prec: u8, active: bool, depth: u32) -> Result<Int, Failure> {
        let Some((first, rest)) = self.rest.split_first() else {
            return Err(self.expected("an operand in #if expression"));
        };
        if depth == parser::MAX_DEPTH {
            return Err(Failure::at(
                first.loc,
                "#if expression is nested too deeply",
            ));
        }
        self.rest = rest;
        let mut left = match first.text.as_ref() {
            "(" => {
                let inner = self.expr(0, active, depth + 1)?;
                if !self.eat(TokenKind::RParen) {
                    return Err(self.expected("')' in #if expression"));
                }
                inner
            }
            "+" | "-" | "~" | "!" => {
                let arg = self.expr(12, active, depth + 1)?;
                match first.text.as_ref() {
                    "-" => Int::ZERO.binary(first, arg, active)?,
                    "~" => Int {
                        bits: !arg.bits,
                        ..arg
                    },
                    "!" => Int::boolean(arg.bits == 0),
                    _ => arg,
                }
            }
            text if ["'", "L'", "u'", "U'"].iter().any(|p| text.starts_with(p)) => {
                character(first)?
            }
            text if text.as_bytes()[0].is_ascii_digit() => {
                let (bits, suffix) =
                    parser::integer_literal(text).map_err(|msg| Failure::at(first.loc, msg))?;
                Int {
                    bits,
                    unsigned: bits > i64::MAX as u64 || suffix.contains(['u', 'U']),
                }
            }
            text if is_ident(text) => Int::ZERO,
            _ => {
                return Err(Failure::at(
                    first.loc,
                    format!(
                        "expected an operand in #if expression, found '{}'",
                        first.text
                    ),
                ));
            }
        };

        while let Some((op, rest)) = self.rest.split_first() {
            let text = op.text.as_ref();
            let prec = match text {
                "," => 0,
                "?" => 1,
                "||" => 2,
                "&&" => 3,
                "|" => 4,
                "^" => 5,
                "&" => 6,
                "==" | "!=" => 7,
                "<" | "<=" | ">" | ">=" => 8,
                "<<" | ">>" => 9,
                "+" | "-" => 10,
                "*" | "/" | "%" => 11,
                _ => break,
            };
            if prec < min_prec {
                break;
            }
            self.rest = rest;
            if text == "?" {
                let yes = self.expr(0, active && left.bits != 0, depth + 1)?;
                if !self.eat(TokenKind::Colon) {
                    return Err(self.expected("':' in #if expression"));
                }
                let no = self.expr(1, active && left.bits == 0, depth + 1)?;
                left = Int {
                    bits: if left.bits != 0 { yes.bits } else { no.bits },
                    unsigned: yes.unsigned || no.unsigned,
                };
            } else {
                let skip = (text == "&&" && left.bits == 0) || (text == "||" && left.bits != 0);
                let right = self.expr(prec + 1, active && !skip, depth + 1)?;
                left = left.binary(op, right, active)?;
            }
        }
        Ok(left)
    }
}

fn character(tok: &Token) -> Result<Int, Failure> {
    let literal = lexer::Token {
        kind: TokenKind::CharLiteral,
        start: 0,
        len: tok.text.len() as u32,
    };
    let mut value = Int::ZERO;
    value.bits = lexer::character(tok.text.as_bytes(), literal).map_err(|error| {
        let mut loc = tok.loc;
        loc.column = loc.column.saturating_add(error.pos.unwrap_or(0));
        Failure::at(loc, error.msg.clone())
    })? as u64;
    if tok.text.starts_with(['u', 'U']) {
        value.bits &= u64::from(u32::MAX);
        value.unsigned = true;
    }
    Ok(value)
}

// All signed types act like intmax_t in preprocessing expressions, and all
// unsigned types like uintmax_t. Keep their bit patterns for conversions.
#[derive(Clone, Copy)]
struct Int {
    bits: u64,
    unsigned: bool,
}

impl Int {
    const ZERO: Self = Self {
        bits: 0,
        unsigned: false,
    };

    fn boolean(value: bool) -> Self {
        Self {
            bits: u64::from(value),
            unsigned: false,
        }
    }

    fn widen(self, unsigned: bool) -> i128 {
        if unsigned {
            self.bits as i128
        } else {
            self.bits as i64 as i128
        }
    }

    fn binary(self, op: &Token, rhs: Self, active: bool) -> Result<Self, Failure> {
        let text = op.text.as_ref();
        // Unlike other arithmetic operators, shifts keep the left operand's type.
        let unsigned = self.unsigned || (rhs.unsigned && !matches!(text, "<<" | ">>"));
        let a = self.widen(unsigned);
        let b = rhs.widen(unsigned);
        let overflow = || Failure::at(op.loc, "signed integer overflow in #if expression");
        let value = match text {
            "||" => return Ok(Self::boolean(a != 0 || b != 0)),
            "&&" => return Ok(Self::boolean(a != 0 && b != 0)),
            "==" => return Ok(Self::boolean(a == b)),
            "!=" => return Ok(Self::boolean(a != b)),
            "<" => return Ok(Self::boolean(a < b)),
            "<=" => return Ok(Self::boolean(a <= b)),
            ">" => return Ok(Self::boolean(a > b)),
            ">=" => return Ok(Self::boolean(a >= b)),
            "," if !active => return Ok(rhs),
            "," => return Err(Failure::at(op.loc, "comma operator in #if expression")),
            _ if !active => 0,
            "|" => a | b,
            "^" => a ^ b,
            "&" => a & b,
            "+" => a + b,
            "-" => a - b,
            // Only unsigned products can exceed i128; those wrap modulo 2^64.
            "*" => a.wrapping_mul(b),
            "/" | "%" if b == 0 => {
                return Err(Failure::at(op.loc, "division by zero in #if expression"));
            }
            "/" | "%" if a == i64::MIN as i128 && b == -1 => return Err(overflow()),
            "/" => a / b,
            "%" => a % b,
            "<<" | ">>" if !(0..64).contains(&b) => {
                return Err(Failure::at(
                    op.loc,
                    "shift count outside 0..63 in #if expression",
                ));
            }
            "<<" if a < 0 => {
                return Err(Failure::at(
                    op.loc,
                    "left shift of a negative value in #if expression",
                ));
            }
            "<<" => a << b,
            ">>" => a >> b,
            _ => unreachable!("not a binary operator"),
        };
        if !unsigned && i64::try_from(value).is_err() {
            return Err(overflow());
        }
        Ok(Self {
            bits: value as u64,
            unsigned,
        })
    }
}
