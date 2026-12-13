//! Object types for one translation unit. Derived types are interned so
//! compatibility is an id comparison, even for pointers to recursive structs.

use std::collections::HashMap;
use std::ops::Index;

use crate::ast::Width;
use crate::diag::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ty(usize);

impl Ty {
    pub const INT: Self = Self(0);
    pub const CHAR: Self = Self(1);

    pub fn integer(self) -> bool {
        self == Self::INT || self == Self::CHAR
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Int,
    Char,
    Pointer(Ty),
    Array(Ty, u32),
    Struct(usize),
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
            Kind::Int => Width::Int,
            Kind::Char => Width::Char,
            Kind::Pointer(_) => Width::Pointer,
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
}

pub struct Types<'a> {
    layouts: Vec<Layout>,
    derived: HashMap<Kind, Ty>,
    fields: Vec<Vec<Field<'a>>>,
}

impl Index<Ty> for Types<'_> {
    type Output = Layout;

    fn index(&self, ty: Ty) -> &Layout {
        &self.layouts[ty.0]
    }
}

impl<'a> Types<'a> {
    pub fn new() -> Self {
        Self {
            layouts: vec![
                Layout {
                    kind: Kind::Int,
                    size: 4,
                    align: 4,
                },
                Layout {
                    kind: Kind::Char,
                    size: 1,
                    align: 1,
                },
            ],
            derived: HashMap::new(),
            fields: Vec::new(),
        }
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

    pub fn decay(&mut self, ty: Ty) -> Ty {
        match self[ty].kind {
            Kind::Array(element, _) => self.pointer(element),
            _ => ty,
        }
    }

    // Give the tag an identity before parsing members so a pointer in the
    // definition can refer to the struct being defined.
    pub fn new_struct(&mut self) -> Ty {
        let id = Ty(self.layouts.len());
        self.layouts.push(Layout {
            kind: Kind::Struct(self.fields.len()),
            size: 0,
            align: 1,
        });
        self.fields.push(Vec::new());
        id
    }

    pub fn define_struct(&mut self, ty: Ty, fields: Vec<Field<'a>>, size: u32, align: u32) {
        let Kind::Struct(index) = self[ty].kind else {
            unreachable!()
        };
        self.fields[index] = fields;
        self.layouts[ty.0].size = size;
        self.layouts[ty.0].align = align;
    }

    pub fn field(&self, ty: Ty, name: &str, pos: u32) -> Result<Field<'a>, Error> {
        let Kind::Struct(index) = self[ty].kind else {
            return Err(Error::at(pos, "member access requires a struct"));
        };
        self[ty].complete_size(pos)?;
        self.fields[index]
            .iter()
            .find(|f| f.name == name)
            .copied()
            .ok_or_else(|| Error::at(pos, format!("no member named '{name}'")))
    }
}
