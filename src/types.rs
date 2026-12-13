//! Object and function types for one translation unit. Interning keeps
//! compatibility checks constant-time even for recursive declarations.

use std::collections::HashMap;
use std::ops::Index;

use crate::ast::{BitField, Width};
use crate::diag::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ty(usize);

impl Ty {
    // Integer types in increasing rank. After promotion signed/unsigned
    // pairs are adjacent, even when two ranks have the same size (LP64).
    pub const BOOL: Self = Self(0);
    pub const CHAR: Self = Self(1);
    pub const SCHAR: Self = Self(2);
    pub const UCHAR: Self = Self(3);
    pub const SHORT: Self = Self(4);
    pub const USHORT: Self = Self(5);
    pub const INT: Self = Self(6);
    pub const UINT: Self = Self(7);
    pub const LONG: Self = Self(8);
    pub const ULONG: Self = Self(9);
    pub const LLONG: Self = Self(10);
    pub const ULLONG: Self = Self(11);
    pub const FLOAT: Self = Self(12);
    pub const DOUBLE: Self = Self(13);
    pub const VOID: Self = Self(14);
    pub const VA_LIST: Self = Self(16);

    pub fn integer(self) -> bool {
        self.0 <= Self::ULLONG.0
    }

    pub fn arithmetic(self) -> bool {
        self.0 <= Self::DOUBLE.0
    }

    pub fn floating(self) -> bool {
        matches!(self, Self::FLOAT | Self::DOUBLE)
    }

    pub fn unsigned(self) -> bool {
        matches!(
            self,
            Self::BOOL | Self::UCHAR | Self::USHORT | Self::UINT | Self::ULONG | Self::ULLONG
        )
    }

    pub fn promote(self) -> Self {
        Self(self.0.max(Self::INT.0))
    }

    pub fn usual(self, other: Self) -> Self {
        let a = self.promote();
        let b = other.promote();
        if matches!(
            (a, b),
            (Self::LLONG, Self::ULONG) | (Self::ULONG, Self::LLONG)
        ) {
            Self::ULLONG
        } else {
            Self(a.0.max(b.0))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Scalar(Width),
    Pointer(Ty),
    Array(Ty, u32),
    Struct(usize),
    Function(usize),
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub kind: Kind,
    pub size: u32,
    pub align: u32,
}

impl Layout {
    pub fn width(self) -> Width {
        match self.kind {
            Kind::Scalar(width) => width,
            Kind::Function(_) | Kind::Pointer(_) => Width::Pointer,
            Kind::Array(..) | Kind::Struct(_) => Width::Block(self.size),
        }
    }

    pub fn complete_size(self, pos: u32) -> Result<u32, Error> {
        if self.size == 0 {
            Err(Error::at(pos, "incomplete object type"))
        } else {
            Ok(self.size)
        }
    }
}

#[derive(Clone, Copy)]
pub struct Field<'a> {
    pub name: &'a str,
    pub ty: Ty,
    pub offset: u32,
    pub bits: Option<BitField>,
}

impl Field<'_> {
    pub fn width(&self, types: &Types<'_>) -> Width {
        self.bits
            .map_or_else(|| types[self.ty].width(), Width::Bits)
    }
}

struct Record<'a> {
    union: bool,
    fields: Vec<Field<'a>>,
}

pub struct Signature {
    pub params: Vec<Ty>,
    pub result: Ty,
    pub variadic: bool,
}

pub struct Types<'a> {
    layouts: Vec<Layout>,
    derived: HashMap<Kind, Ty>,
    records: Vec<Record<'a>>,
    signatures: Vec<Signature>,
}

impl Index<Ty> for Types<'_> {
    type Output = Layout;

    fn index(&self, ty: Ty) -> &Layout {
        &self.layouts[ty.0]
    }
}

impl<'a> Types<'a> {
    pub fn new() -> Self {
        use Width::*;
        let mut types = Self {
            layouts: Vec::with_capacity(32),
            derived: HashMap::new(),
            records: Vec::new(),
            signatures: Vec::new(),
        };
        for (width, size) in [
            (Bool, 1),
            (Char, 1),
            (Char, 1),
            (UChar, 1),
            (Short, 2),
            (UShort, 2),
            (Int, 4),
            (UInt, 4),
            (Long, 8),
            (ULong, 8),
            (Long, 8),
            (ULong, 8),
            (Float, 4),
            (Double, 8),
            (Void, 0),
        ] {
            types.layouts.push(Layout {
                kind: Kind::Scalar(width),
                size,
                align: size.max(1),
            });
        }
        // SysV va_list is an array of one record; parameter adjustment
        // must pass the original cursor, not a copy of the record.
        let cursor = types.new_struct(false);
        types.define_struct(cursor, Vec::new(), 24, 8);
        let list = types.intern(Kind::Array(cursor, 1), 24, 8);
        debug_assert_eq!(list, Ty::VA_LIST);
        types
    }

    fn intern(&mut self, kind: Kind, size: u32, align: u32) -> Ty {
        *self.derived.entry(kind).or_insert_with(|| {
            let id = Ty(self.layouts.len());
            self.layouts.push(Layout { kind, size, align });
            id
        })
    }

    pub fn pointer(&mut self, target: Ty) -> Ty {
        self.intern(Kind::Pointer(target), 8, 8)
    }

    pub fn array(&mut self, element: Ty, count: u32, pos: u32) -> Result<Ty, Error> {
        let layout = self[element];
        let size = layout
            .complete_size(pos)?
            .checked_mul(count)
            .filter(|&size| size <= i32::MAX as u32)
            .ok_or_else(|| Error::at(pos, "array is too large"))?;
        Ok(self.intern(Kind::Array(element, count), size, layout.align))
    }

    pub fn function(&mut self, params: &[Ty], result: Ty, variadic: bool) -> Ty {
        let index = self
            .signatures
            .iter()
            .position(|s| s.result == result && s.variadic == variadic && s.params == params)
            .unwrap_or_else(|| {
                self.signatures.push(Signature {
                    params: params.to_vec(),
                    result,
                    variadic,
                });
                self.signatures.len() - 1
            });
        self.intern(Kind::Function(index), 0, 1)
    }

    pub fn signature(&self, ty: Ty) -> &Signature {
        let Kind::Function(index) = self[ty].kind else {
            unreachable!()
        };
        &self.signatures[index]
    }

    pub fn decay(&mut self, ty: Ty) -> Ty {
        match self[ty].kind {
            Kind::Array(element, _) => self.pointer(element),
            Kind::Function(_) => self.pointer(ty),
            _ => ty,
        }
    }

    pub fn new_struct(&mut self, union: bool) -> Ty {
        let id = Ty(self.layouts.len());
        self.layouts.push(Layout {
            kind: Kind::Struct(self.records.len()),
            size: 0,
            align: 1,
        });
        self.records.push(Record {
            union,
            fields: Vec::new(),
        });
        id
    }

    pub fn define_struct(&mut self, ty: Ty, fields: Vec<Field<'a>>, size: u32, align: u32) {
        let Kind::Struct(index) = self[ty].kind else {
            unreachable!()
        };
        self.records[index].fields = fields;
        self.layouts[ty.0].size = size;
        self.layouts[ty.0].align = align;
    }

    pub fn is_union(&self, ty: Ty) -> bool {
        matches!(self[ty].kind,Kind::Struct(index) if self.records[index].union)
    }

    pub fn fields(&self, ty: Ty) -> &[Field<'a>] {
        let Kind::Struct(index) = self[ty].kind else {
            unreachable!()
        };
        &self.records[index].fields
    }

    pub fn field(&self, ty: Ty, name: &str, pos: u32) -> Result<Field<'a>, Error> {
        if !matches!(self[ty].kind, Kind::Struct(_)) {
            return Err(Error::at(pos, "member access requires a struct"));
        }
        self[ty].complete_size(pos)?;
        self.fields(ty)
            .iter()
            .find(|f| f.name == name)
            .copied()
            .ok_or_else(|| Error::at(pos, format!("no member named '{name}'")))
    }
}
