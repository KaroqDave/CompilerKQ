//! Compare the arguments of printf and scanf with a literal format string.

use super::*;
use crate::preprocess::Format;
use crate::warnings::Flag;
use std::ops::Range;

pub(super) struct Check {
    format: Format,
    /// The string without its terminator, its first token and position.
    text: Option<(Vec<u8>, Option<Token>, u32)>,
    /// The type of each checked argument, or none for a null pointer.
    args: Vec<Option<Ty>>,
}

/// The functions of the C library, whose attributes the parser never sees.
/// Like gcc, know some by name alone. The others have their attribute from a
/// `system` header, as a project can use the name for something else.
pub(super) fn library(name: &str, system: bool) -> Option<Format> {
    // With a 'v' in front they take a va_list, whose types are unknown.
    let plain = name.strip_prefix('v').unwrap_or(name);
    let (scanf, string) = match plain {
        "printf" => (false, 1),
        "fprintf" | "sprintf" => (false, 2),
        "snprintf" => (false, 3),
        "scanf" => (true, 1),
        "fscanf" | "sscanf" => (true, 2),
        "warn" | "warnx" if system => (false, 1),
        "dprintf" | "asprintf" | "syslog" | "err" | "errx" if system => (false, 2),
        _ => return None,
    };
    Some(Format {
        scanf,
        string,
        first: if plain == name { string + 1 } else { 0 },
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Length {
    Plain,
    Char,
    Short,
    Long,
    LongLong,
    Size,
    Max,
    Difference,
    LongDouble,
}

impl Length {
    fn read(text: &[u8]) -> (Self, usize) {
        match text {
            [b'h', b'h', ..] => (Self::Char, 2),
            [b'h', ..] => (Self::Short, 1),
            [b'l', b'l', ..] => (Self::LongLong, 2),
            [b'l', ..] => (Self::Long, 1),
            [b'q', ..] => (Self::LongLong, 1),
            [b'z' | b'Z', ..] => (Self::Size, 1),
            [b'j', ..] => (Self::Max, 1),
            [b't', ..] => (Self::Difference, 1),
            [b'L', ..] => (Self::LongDouble, 1),
            _ => (Self::Plain, 0),
        }
    }

    fn integer(self, signed: bool) -> (Ty, Option<&'static str>) {
        let pick = |a, b| if signed { a } else { b };
        let named = |ty, a, b| (ty, Some(if signed { a } else { b }));
        match self {
            Self::Plain => (pick(Ty::INT, Ty::UINT), None),
            Self::Char => (pick(Ty::SCHAR, Ty::UCHAR), None),
            Self::Short => (pick(Ty::SHORT, Ty::USHORT), None),
            Self::Long => (pick(Ty::LONG, Ty::ULONG), None),
            Self::LongLong | Self::LongDouble => (pick(Ty::LLONG, Ty::ULLONG), None),
            Self::Size => named(pick(Ty::LONG, Ty::ULONG), "signed size_t", "size_t"),
            Self::Max => named(pick(Ty::LONG, Ty::ULONG), "intmax_t", "uintmax_t"),
            Self::Difference => named(pick(Ty::LONG, Ty::ULONG), "ptrdiff_t", "unsigned ptrdiff_t"),
        }
    }
}

// What a conversion reads or stores. Text may be any kind of char.
struct Wanted {
    ty: Ty,
    name: Option<&'static str>,
    pointers: usize,
}

fn wanted(scanf: bool, conversion: u8, length: Length) -> Option<Wanted> {
    use Length::*;
    let (ty, name, pointers) = match conversion {
        b'd' | b'i' => {
            let (ty, name) = length.integer(true);
            (ty, name, 0)
        }
        b'B' if scanf => return None,
        b'u' | b'x' | b'X' | b'o' | b'b' | b'B' => {
            let (ty, name) = length.integer(false);
            (ty, name, 0)
        }
        b'e' | b'E' | b'f' | b'F' | b'g' | b'G' | b'a' | b'A' => match length {
            LongDouble => (Ty::LONG_DOUBLE, None, 0),
            Plain if scanf => (Ty::FLOAT, None, 0),
            Plain | Long => (Ty::DOUBLE, None, 0),
            _ => return None,
        },
        b'c' if scanf && length == Plain => (Ty::CHAR, None, 0),
        b'c' if length == Plain => (Ty::INT, None, 0),
        b'c' | b'C' if matches!(length, Plain | Long) => {
            (Ty::UINT, Some(if scanf { "wchar_t" } else { "wint_t" }), 0)
        }
        b's' | b'[' if length == Plain => (Ty::CHAR, None, usize::from(!scanf)),
        b's' | b'S' | b'[' if matches!(length, Plain | Long) => {
            (Ty::INT, Some("wchar_t"), usize::from(!scanf))
        }
        b'p' if length == Plain => (Ty::VOID, None, 1),
        b'n' => {
            let (ty, name) = length.integer(true);
            (ty, name, usize::from(!scanf))
        }
        _ => return None,
    };
    Some(Wanted {
        ty,
        name,
        pointers: pointers + usize::from(scanf),
    })
}

fn same_integer(a: Ty, b: Ty) -> bool {
    let signed = |ty| match ty {
        Ty::CHAR | Ty::UCHAR => Ty::SCHAR,
        Ty::USHORT => Ty::SHORT,
        Ty::UINT => Ty::INT,
        Ty::ULONG => Ty::LONG,
        Ty::ULLONG => Ty::LLONG,
        other => other,
    };
    signed(a) == signed(b)
}

impl Check {
    #[cold]
    pub fn argument(&mut self, parser: &Parser, ast: &Ast, n: usize, arg: ParsedExpr, at: Token) {
        let n = n as u32 + 1;
        if n == self.format.string && arg.form == Form::STRING {
            if let Expr::Global(DataRef::Bytes(start), Width::Block(len)) = ast.expr(arg.id) {
                let text = &parser.data.bytes[start as usize..][..len as usize - 1];
                let token = Some(at).filter(|t| t.kind == TokenKind::StringLiteral);
                self.text = Some((text.to_vec(), token, at.start));
            }
        } else if self.format.first != 0 && n >= self.format.first {
            let null = arg.is_null(ast) && !arg.ty.integer();
            self.args.push((!null).then_some(arg.ty));
        }
    }
}

struct Checker<'c, 'p, 'a, 'input> {
    parser: &'p mut Parser<'a, 'input>,
    check: &'c Check,
    text: &'c [u8],
    literal: Option<Token>,
    pos: u32,
    next: usize,
}

impl<'a, 'input> Parser<'a, 'input> {
    #[cold]
    pub(super) fn format_check(&self, ast: &Ast, callee: ExprId) -> Option<Box<Check>> {
        let Expr::Function(id) = ast.expr(callee) else {
            return None;
        };
        let name = self.funcs[id.0 as usize].name;
        let lints = self.lints.as_ref()?;
        let format = lints.format(name).or_else(|| {
            // A project can have its own function of the same name.
            library(name, false).filter(|_| !self.internal.contains(name))
        })?;
        Some(Box::new(Check {
            format,
            text: None,
            args: Vec::new(),
        }))
    }

    #[cold]
    pub(super) fn finish_format(&mut self, check: &Check) {
        let Some((text, literal, pos)) = &check.text else {
            return;
        };
        Checker {
            parser: self,
            check,
            text,
            literal: *literal,
            pos: *pos,
            next: 0,
        }
        .run();
    }
}

impl Checker<'_, '_, '_, '_> {
    // The offset in the source of a directive. Escape sequences make the
    // literal longer than its text, so count the percent signs.
    fn position(&self, at: usize) -> u32 {
        let skip = self.text[..at].iter().filter(|&&b| b == b'%').count();
        self.literal
            .and_then(|token| {
                let bytes = self.parser.lexer.bytes(token);
                let mut percents = bytes.iter().enumerate().filter(|(_, b)| **b == b'%');
                percents.nth(skip).map(|(i, _)| token.start + i as u32)
            })
            .unwrap_or(self.pos)
    }

    fn warn(&mut self, flag: Flag, directive: Option<Range<usize>>, msg: &str) {
        let (pos, until) = match directive {
            Some(at) => {
                let pos = self.position(at.start);
                (pos, (pos != self.pos).then_some(pos + at.len() as u32))
            }
            None => (self.pos, None),
        };
        self.parser.lexer.warn(flag, pos, until, msg);
    }

    fn run(&mut self) {
        let text = self.text;
        if text.is_empty() {
            let kind = if self.check.format.scanf {
                "scanf"
            } else {
                "printf"
            };
            let msg = format!("zero-length gnu_{kind} format string");
            return self.warn(Flag::FormatZeroLength, None, &msg);
        }
        if text.contains(&0) {
            return self.warn(Flag::FormatContainsNul, None, "embedded '\\0' in format");
        }
        let mut i = 0;
        while let Some(skip) = text[i..].iter().position(|&b| b == b'%') {
            let start = i + skip;
            match self.directive(start) {
                Some(end) => i = end,
                None => return,
            }
        }
        if self.next < self.check.args.len() && self.check.format.first != 0 {
            self.warn(Flag::FormatExtraArgs, None, "too many arguments for format");
        }
    }

    /// Checks one directive and returns where it ends. `None` gives up,
    /// because the arguments of later directives are no longer known.
    fn directive(&mut self, start: usize) -> Option<usize> {
        let text = self.text;
        let scanf = self.check.format.scanf;
        let mut i = start + 1;
        let at = |i: usize| text.get(i).copied();
        if at(i) == Some(b'%') {
            return Some(i + 1);
        }
        if i == text.len() {
            self.warn(
                Flag::Format,
                Some(start..i),
                "spurious trailing '%' in format",
            );
            return None;
        }
        let digits = |mut i: usize| {
            while at(i).is_some_and(|b| b.is_ascii_digit()) {
                i += 1;
            }
            i
        };
        // Numbered arguments can come in any order.
        if digits(i) != i && at(digits(i)) == Some(b'$') {
            return None;
        }
        let mut store = true;
        if scanf {
            store = at(i) != Some(b'*');
            i = digits(i + usize::from(!store));
            if at(i) == Some(b'm') {
                // The size of the buffer to allocate depends on the text.
                return None;
            }
        } else {
            while matches!(at(i), Some(b'-' | b'+' | b' ' | b'#' | b'0' | b'\'' | b'I')) {
                i += 1;
            }
            if at(i) == Some(b'*') {
                i += 1;
                self.star(start..i, "width")?;
            } else {
                i = digits(i);
            }
            if at(i) == Some(b'.') {
                i += 1;
                if at(i) == Some(b'*') {
                    i += 1;
                    self.star(start..i, "precision")?;
                } else {
                    i = digits(i + usize::from(at(i) == Some(b'-')));
                }
            }
        }
        let (length, len) = Length::read(&text[i..]);
        let modifier = &text[i..i + len];
        i += len;
        let Some(conversion) = at(i) else {
            let msg = "conversion lacks type at end of format";
            self.warn(Flag::Format, Some(start..i), msg);
            return None;
        };
        i += 1;
        if conversion == b'm' && !scanf {
            return Some(i);
        }
        let Some(wanted) = wanted(scanf, conversion, length) else {
            let text = char::from(conversion);
            if wanted(scanf, conversion, Length::Plain).is_none() && conversion.is_ascii_graphic() {
                let msg = format!("unknown conversion type character '{text}' in format");
                self.warn(Flag::Format, Some(start..i), &msg);
            }
            return None;
        };
        if conversion == b'[' {
            // A bracket right at the start belongs to the set.
            i += usize::from(at(i) == Some(b'^'));
            i += 1;
            i += text.get(i..)?.iter().position(|&b| b == b']')? + 1;
        }
        if !store || self.check.format.first == 0 {
            return Some(i);
        }
        let modifier = String::from_utf8_lossy(modifier);
        let name = format!("%{modifier}{}", char::from(conversion));
        let kind = self.describe(&wanted);
        let Some(&arg) = self.check.args.get(self.next) else {
            let msg = format!("format '{name}' expects a matching '{kind}' argument");
            self.warn(Flag::Format, Some(start..i), &msg);
            return None;
        };
        self.next += 1;
        if let Some(ty) = arg.filter(|&ty| !self.matches(&wanted, ty)) {
            let msg = format!(
                "format '{name}' expects argument of type '{kind}', but argument {} has type '{}'",
                self.check.format.first as usize + self.next - 1,
                self.parser.describe(ty)
            );
            self.warn(Flag::Format, Some(start..i), &msg);
        }
        Some(i)
    }

    fn star(&mut self, at: Range<usize>, what: &str) -> Option<()> {
        if self.check.format.first == 0 {
            return Some(());
        }
        let what = if what == "width" {
            "field width specifier '*'"
        } else {
            "field precision specifier '.*'"
        };
        let Some(&arg) = self.check.args.get(self.next) else {
            let msg = format!("{what} expects a matching 'int' argument");
            self.warn(Flag::Format, Some(at), &msg);
            return None;
        };
        self.next += 1;
        if let Some(ty) = arg.filter(|&ty| !same_integer(ty, Ty::INT)) {
            let msg = format!(
                "{what} expects argument of type 'int', but argument {} has type '{}'",
                self.check.format.first as usize + self.next - 1,
                self.parser.describe(ty)
            );
            self.warn(Flag::Format, Some(at), &msg);
        }
        Some(())
    }

    // Arguments shorter than int were promoted.
    fn promoted(wanted: &Wanted) -> Ty {
        if wanted.pointers == 0 && wanted.ty.integer() {
            wanted.ty.promote()
        } else {
            wanted.ty
        }
    }

    fn describe(&self, wanted: &Wanted) -> String {
        let name = match wanted.name {
            Some(name) => name.to_owned(),
            None => {
                let mut ty = Self::promoted(wanted);
                if wanted.pointers == 0 && matches!(wanted.ty, Ty::UCHAR | Ty::USHORT) {
                    ty = Ty::INT;
                }
                self.parser.describe(ty)
            }
        };
        if wanted.pointers == 0 {
            name
        } else {
            format!("{name} {}", "*".repeat(wanted.pointers))
        }
    }

    fn matches(&self, wanted: &Wanted, mut ty: Ty) -> bool {
        for _ in 0..wanted.pointers {
            let Kind::Pointer(target) = self.parser.types[ty].kind else {
                return false;
            };
            ty = target.unqualified();
        }
        // Signedness alone makes no difference, nor does the target of a
        // pointer that only its address is needed from.
        wanted.ty == Ty::VOID || ty == wanted.ty || same_integer(ty, Self::promoted(wanted))
    }
}
