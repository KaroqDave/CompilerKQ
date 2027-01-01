//! Object and function types for one translation unit. Interning keeps
//! compatibility checks constant-time even for recursive declarations.

use crate::hash::{HashMap, HashSet};
use std::ops::Index;

use crate::ast::{Abi, AbiClass, BitField, Slot, Width};
use crate::diag::{Error, Question};

/// A set of type qualifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quals(pub u8);

impl Quals {
    pub const NONE: Self = Self(0);
    pub const CONST: Self = Self(1);
    pub const VOLATILE: Self = Self(2);
    pub const RESTRICT: Self = Self(4);

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for Quals {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl std::ops::BitOrAssign for Quals {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// The index of a layout, with qualifiers in the top bits. Those of an
/// array belong to its elements (C11 6.7.3), and a function has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ty(u32);

const QUALS_SHIFT: u32 = 29;
const INDEX: u32 = (1 << QUALS_SHIFT) - 1;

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
    pub const LONG_DOUBLE: Self = Self(14);
    pub const VOID: Self = Self(15);
    pub const VA_LIST: Self = Self(17);

    pub fn quals(self) -> Quals {
        Quals((self.0 >> QUALS_SHIFT) as u8)
    }

    pub fn unqualified(self) -> Self {
        Self(self.0 & INDEX)
    }

    /// Only for types that are neither an array nor a function.
    pub fn with(self, quals: Quals) -> Self {
        Self(self.0 | u32::from(quals.0) << QUALS_SHIFT)
    }

    // The questions below are about values, which have no qualifiers.
    pub fn integer(self) -> bool {
        debug_assert_eq!(self, self.unqualified());
        self.0 <= Self::ULLONG.0
    }

    pub fn arithmetic(self) -> bool {
        debug_assert_eq!(self, self.unqualified());
        self.0 <= Self::LONG_DOUBLE.0
    }

    pub fn floating(self) -> bool {
        matches!(self, Self::FLOAT | Self::DOUBLE | Self::LONG_DOUBLE)
    }

    pub fn unsigned(self) -> bool {
        matches!(
            self,
            Self::BOOL | Self::UCHAR | Self::USHORT | Self::UINT | Self::ULONG | Self::ULLONG
        )
    }

    /// Whether two integer types differ in nothing but their sign.
    pub fn sign_differs(self, other: Self) -> bool {
        let class = |ty: Self| match ty.unqualified() {
            Self::CHAR | Self::SCHAR | Self::UCHAR => Some(Self::CHAR),
            Self::SHORT | Self::USHORT => Some(Self::SHORT),
            Self::INT | Self::UINT => Some(Self::INT),
            Self::LONG | Self::ULONG => Some(Self::LONG),
            Self::LLONG | Self::ULLONG => Some(Self::LLONG),
            _ => None,
        };
        self.unqualified() != other.unqualified()
            && class(self).is_some()
            && class(self) == class(other)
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
    // An omitted bound is incomplete. A trailing [0] member has known size zero.
    Array(Ty, Option<u32>),
    // The slot holds the byte size captured at the declaration.
    Vla(Ty, Slot),
    Struct(usize),
    Function(usize),
    // The type under _Atomic, and its width. A load converts to this type
    // and everything else must treat the object specially.
    Atomic(Ty, Width),
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub kind: Kind,
    pub size: u32,
    pub align: u32,
}

impl Layout {
    // SysV raises alignment for standalone arrays, without changing
    // _Alignof or the layout of arrays inside records.
    pub fn object_align(self) -> u32 {
        if matches!(self.kind, Kind::Array(..)) && self.size >= 16 {
            self.align.max(16)
        } else {
            self.align
        }
    }

    pub fn width(self) -> Width {
        match self.kind {
            Kind::Scalar(width) | Kind::Atomic(_, width) => width,
            Kind::Function(_) | Kind::Pointer(_) => Width::Pointer,
            Kind::Array(..) | Kind::Vla(..) | Kind::Struct(_) => Width::Block(self.size),
        }
    }

    pub fn complete_size(self, pos: u32) -> Result<u32, Error> {
        if self.size == 0 && !matches!(self.kind, Kind::Array(_, Some(0))) {
            Err(Error::at(pos, "incomplete object type"))
        } else {
            Ok(self.size)
        }
    }

    pub fn stride(self, pos: u32) -> Result<u32, Error> {
        let size = self.complete_size(pos)?;
        if size == 0 {
            return Err(Error::at(pos, "pointer arithmetic on a zero-length array"));
        }
        Ok(size)
    }
}

#[derive(Clone, Copy)]
pub struct Field<'a> {
    /// Empty only for an anonymous struct or union member.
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
    flexible: bool,
    // Some member is const, perhaps inside a nested record.
    read_only: bool,
    integer_bytes: u16,
    aligned_offsets: u16,
    classes: [AbiClass; 2],
    fields: Vec<Field<'a>>,
}

pub struct Signature {
    pub params: Vec<Ty>,
    pub result: Ty,
    pub variadic: bool,
}

pub struct Checkpoint {
    layouts: usize,
    records: usize,
    signatures: usize,
}

pub struct Types<'a> {
    layouts: Vec<Layout>,
    derived: HashMap<Kind, Ty>,
    records: Vec<Record<'a>>,
    signatures: Vec<Signature>,
    // Sorted by result, variadic flag and parameter types. The layouts
    // and signatures themselves keep stable indices in declaration order.
    function_types: Vec<Ty>,
    // Whether there is any atomic type. Most files have none.
    atomic: bool,
}

impl Index<Ty> for Types<'_> {
    type Output = Layout;

    fn index(&self, ty: Ty) -> &Layout {
        &self.layouts[(ty.0 & INDEX) as usize]
    }
}

impl<'a> Types<'a> {
    pub fn new() -> Self {
        use Width::*;
        let mut types = Self {
            layouts: Vec::with_capacity(32),
            derived: HashMap::default(),
            records: Vec::new(),
            signatures: Vec::new(),
            function_types: Vec::new(),
            atomic: false,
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
            (LongDouble, 16),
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
        types.define_struct(cursor, Vec::new(), 24, 8, 0);
        let list = types.intern(Kind::Array(cursor, Some(1)), 24, 8);
        debug_assert_eq!(list, Ty::VA_LIST);
        types
    }

    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            layouts: self.layouts.len(),
            records: self.records.len(),
            signatures: self.signatures.len(),
        }
    }

    pub fn rollback(&mut self, checkpoint: Checkpoint, incomplete: &[Ty]) {
        // Remove interned keys too: their indices may be reused by the next
        // declaration, including arrays sized from a rejected definition.
        for layout in self.layouts.drain(checkpoint.layouts..) {
            if matches!(
                layout.kind,
                Kind::Pointer(_) | Kind::Array(..) | Kind::Vla(..) | Kind::Atomic(..)
            ) {
                self.derived.remove(&layout.kind);
            }
        }
        self.records.truncate(checkpoint.records);
        if self.signatures.len() > checkpoint.signatures {
            self.function_types
                .retain(|ty| (ty.0 as usize) < checkpoint.layouts);
            self.signatures.truncate(checkpoint.signatures);
        }
        for &ty in incomplete {
            let layout = &mut self.layouts[ty.0 as usize];
            let Kind::Struct(index) = layout.kind else {
                unreachable!()
            };
            layout.size = 0;
            layout.align = 1;
            let record = &mut self.records[index];
            record.fields.clear();
            record.flexible = false;
            record.read_only = false;
            record.integer_bytes = 0;
            record.aligned_offsets = 0;
            record.classes = [AbiClass::Empty; 2];
        }
    }

    fn intern(&mut self, kind: Kind, size: u32, align: u32) -> Ty {
        *self.derived.entry(kind).or_insert_with(|| {
            let id = Ty(self.layouts.len() as u32);
            self.layouts.push(Layout { kind, size, align });
            id
        })
    }

    // C11 6.2.7: an unspecified array bound is compatible with a known
    // one. Carry the known bounds through pointers and prototypes, even
    // when different declarations supply them for different parameters.
    pub fn composite(&mut self, a: Ty, b: Ty) -> Option<Ty> {
        if a == b {
            return Some(a);
        }
        if a.quals() != b.quals() {
            return None;
        }
        match (self[a].kind, self[b].kind) {
            (Kind::Pointer(x), Kind::Pointer(y)) => {
                let target = self.composite(x, y)?;
                Some(self.pointer(target).with(a.quals()))
            }
            (Kind::Array(x, n), Kind::Array(y, m)) if n == m || n.is_none() || m.is_none() => {
                let element = self.composite(x, y)?;
                self.array(element, n.or(m), 0).ok()
            }
            (Kind::Vla(x, slot), Kind::Vla(y, _) | Kind::Array(y, _))
            | (Kind::Array(y, _), Kind::Vla(x, slot)) => {
                let element = self.composite(x, y)?;
                Some(self.vla(element, slot))
            }
            (Kind::Function(i), Kind::Function(j)) => {
                let (x, y) = (&self.signatures[i], &self.signatures[j]);
                if x.variadic != y.variadic || x.params.len() != y.params.len() {
                    return None;
                }
                let variadic = x.variadic;
                let mut params = x.params.clone();
                let result = self.composite(x.result, y.result)?;
                for (n, param) in params.iter_mut().enumerate() {
                    *param = self.composite(*param, self.signatures[j].params[n])?;
                }
                Some(self.function(&params, result, variadic))
            }
            _ => None,
        }
    }

    /// Whether two types are compatible apart from qualifiers anywhere in
    /// them. gcc only warns about such differences in a conversion.
    pub fn similar(&self, mut a: Ty, mut b: Ty) -> bool {
        loop {
            (a, b) = (a.unqualified(), b.unqualified());
            if a == b {
                return true;
            }
            (a, b) = match (self[a].kind, self[b].kind) {
                (Kind::Pointer(x), Kind::Pointer(y)) | (Kind::Atomic(x, _), Kind::Atomic(y, _)) => {
                    (x, y)
                }
                (Kind::Array(x, n), Kind::Array(y, m)) if n == m || n.is_none() || m.is_none() => {
                    (x, y)
                }
                (Kind::Vla(x, _), Kind::Vla(y, _) | Kind::Array(y, _))
                | (Kind::Array(x, _), Kind::Vla(y, _)) => (x, y),
                (Kind::Function(i), Kind::Function(j)) => {
                    let (x, y) = (&self.signatures[i], &self.signatures[j]);
                    if x.variadic != y.variadic
                        || x.params.len() != y.params.len()
                        || !x
                            .params
                            .iter()
                            .zip(&y.params)
                            .all(|(&x, &y)| self.similar(x, y))
                    {
                        return false;
                    }
                    (x.result, y.result)
                }
                _ => return false,
            };
        }
    }

    /// The type that several pointers to `a` or `b` can share once both
    /// targets have the same qualifiers.
    pub fn common_target(&mut self, a: Ty, b: Ty) -> Option<Ty> {
        if a == b {
            return Some(a);
        }
        let quals = self.target_quals(a) | self.target_quals(b);
        let (a, b) = (self.qualified(a, quals), self.qualified(b, quals));
        self.composite(a, b)
    }

    /// The qualifiers of an object type. An array has those of its elements.
    pub fn target_quals(&self, mut ty: Ty) -> Quals {
        while let Kind::Array(element, _) | Kind::Vla(element, _) = self[ty].kind {
            ty = element;
        }
        ty.quals()
    }

    pub fn qualified(&mut self, mut ty: Ty, quals: Quals) -> Ty {
        if quals == Quals::NONE {
            return ty;
        }
        match self[ty].kind {
            Kind::Array(..) | Kind::Vla(..) => {}
            Kind::Function(_) => return ty,
            _ => return ty.with(quals),
        }
        let mut arrays = Vec::new();
        while let Kind::Array(element, _) | Kind::Vla(element, _) = self[ty].kind {
            arrays.push(self[ty]);
            ty = element;
        }
        ty = ty.with(quals);
        while let Some(array) = arrays.pop() {
            let kind = match array.kind {
                Kind::Array(_, count) => Kind::Array(ty, count),
                Kind::Vla(_, slot) => Kind::Vla(ty, slot),
                _ => unreachable!(),
            };
            ty = self.intern(kind, array.size, array.align);
        }
        ty
    }

    /// Whether assignment to the whole object is an error (C11 6.3.2.1).
    pub fn read_only(&self, mut ty: Ty) -> bool {
        let mut quals = ty.quals();
        while let Kind::Array(inner, _) | Kind::Atomic(inner, _) = self[ty].kind {
            ty = inner;
            quals |= ty.quals();
        }
        quals.contains(Quals::CONST)
            || matches!(self[ty].kind, Kind::Struct(i) if self.records[i].read_only)
    }

    /// Whether this is a function type, or one derived from it.
    pub fn function_base(&self, mut ty: Ty) -> bool {
        while let Kind::Pointer(inner)
        | Kind::Array(inner, _)
        | Kind::Vla(inner, _)
        | Kind::Atomic(inner, _) = self[ty].kind
        {
            ty = inner;
        }
        matches!(self[ty].kind, Kind::Function(_))
    }

    pub fn set_read_only(&mut self, ty: Ty) {
        let Kind::Struct(index) = self[ty].kind else {
            unreachable!()
        };
        self.records[index].read_only = true;
    }

    pub fn pointer(&mut self, target: Ty) -> Ty {
        self.intern(Kind::Pointer(target), 8, 8)
    }

    pub fn variably_modified(&self, mut ty: Ty) -> bool {
        while let Kind::Pointer(element) | Kind::Array(element, _) = self[ty].kind {
            ty = element;
        }
        matches!(self[ty].kind, Kind::Vla(..))
    }

    pub fn vla(&mut self, element: Ty, size: Slot) -> Ty {
        self.intern(Kind::Vla(element, size), 0, self[element].align)
    }

    pub fn atomic(&mut self, ty: Ty, pos: u32) -> Result<Ty, Error> {
        let (quals, ty) = (ty.quals(), ty.unqualified());
        let layout = self[ty];
        let valid = match layout.kind {
            Kind::Atomic(..) => return Ok(ty.with(quals)),
            Kind::Scalar(_) | Kind::Pointer(_) => true,
            Kind::Struct(_) => !self.flexible(ty),
            _ => false,
        };
        if !valid || !matches!(layout.size, 1 | 2 | 4 | 8) {
            return Err(Error::at(
                pos,
                "_Atomic requires a complete type of 1, 2, 4 or 8 bytes",
            ));
        }
        self.atomic = true;
        let kind = Kind::Atomic(ty, layout.width());
        let align = layout.align.max(layout.size);
        Ok(self.intern(kind, layout.size, align).with(quals))
    }

    /// The type without _Atomic and qualifiers of its own. Only an
    /// initialization, which is not an atomic access, may use this for a
    /// record.
    #[inline]
    pub fn plain(&self, ty: Ty) -> Ty {
        if !self.atomic {
            return ty.unqualified();
        }
        match self[ty].kind {
            Kind::Atomic(plain, _) => plain,
            _ => ty.unqualified(),
        }
    }

    pub fn array(&mut self, element: Ty, count: Option<u32>, pos: u32) -> Result<Ty, Error> {
        if self.flexible(element) {
            return Err(Error::at(
                pos,
                "array element contains a flexible array member",
            ));
        }
        let layout = self[element];
        let size = layout
            .complete_size(pos)?
            .checked_mul(count.unwrap_or(0))
            .filter(|&size| size <= i32::MAX as u32)
            .ok_or_else(|| Error::at(pos, "array is too large"))?;
        Ok(self.intern(Kind::Array(element, count), size, layout.align))
    }

    pub fn function(&mut self, params: &[Ty], result: Ty, variadic: bool) -> Ty {
        let key = (result, variadic, params);
        let at = match self.function_types.binary_search_by_key(&key, |&ty| {
            let sig = self.signature(ty);
            (sig.result, sig.variadic, sig.params.as_slice())
        }) {
            Ok(i) => return self.function_types[i],
            Err(i) => i,
        };
        let ty = Ty(self.layouts.len() as u32);
        self.layouts.push(Layout {
            kind: Kind::Function(self.signatures.len()),
            size: 0,
            align: 1,
        });
        self.signatures.push(Signature {
            params: params.to_vec(),
            result,
            variadic,
        });
        self.function_types.insert(at, ty);
        ty
    }

    pub fn signature(&self, ty: Ty) -> &Signature {
        let Kind::Function(index) = self[ty].kind else {
            unreachable!()
        };
        &self.signatures[index]
    }

    /// The type of the value that reading an object yields. An atomic
    /// record has none, as a block copy could observe half of an update.
    pub fn decay(&mut self, ty: Ty) -> Ty {
        match self[ty].kind {
            Kind::Atomic(plain, width) if !matches!(width, Width::Block(_)) => plain,
            Kind::Array(element, _) | Kind::Vla(element, _) => self.pointer(element),
            Kind::Function(_) => self.pointer(ty),
            _ => ty,
        }
    }

    pub fn new_struct(&mut self, union: bool) -> Ty {
        let id = Ty(self.layouts.len() as u32);
        self.layouts.push(Layout {
            kind: Kind::Struct(self.records.len()),
            size: 0,
            align: 1,
        });
        self.records.push(Record {
            union,
            flexible: false,
            read_only: false,
            integer_bytes: 0,
            aligned_offsets: 0,
            classes: [AbiClass::Empty; 2],
            fields: Vec::new(),
        });
        id
    }

    pub fn define_packed(&mut self, ty: Ty, mut fields: Vec<Field<'a>>, align: u32) {
        let mut size = 0;
        let mut integer_bytes = 0;
        for field in &mut fields {
            field.offset = if self.is_union(ty) { 0 } else { size };
            if field.offset < 16 {
                integer_bytes |= self.integer_bytes(field.ty) << field.offset;
            }
            size = size.max(field.offset + self[field.ty].size);
        }
        self.define_struct(
            ty,
            fields,
            size.next_multiple_of(align),
            align,
            integer_bytes,
        );
    }

    pub fn define_struct(
        &mut self,
        ty: Ty,
        fields: Vec<Field<'a>>,
        size: u32,
        align: u32,
        integer_bytes: u16,
    ) {
        let Kind::Struct(index) = self[ty].kind else {
            unreachable!()
        };
        self.records[index].flexible = fields
            .iter()
            .any(|f| matches!(self[f.ty].kind, Kind::Array(_, None)) || self.flexible(f.ty));
        let offsets = if size <= 16 {
            fields
                .iter()
                .filter(|f| f.bits.is_none())
                .fold(u16::MAX, |mask, f| {
                    mask & self.aligned_offsets(f.ty).rotate_right(f.offset)
                })
        } else {
            0
        };
        self.records[index].aligned_offsets = offsets;
        self.records[index].classes = if offsets & 1 == 0 {
            [AbiClass::Memory; 2]
        } else if size == 16 && (align == 16 || offsets == 1) {
            self.extended_record(&fields, integer_bytes)
        } else {
            classify(size, integer_bytes)
        };
        self.records[index].integer_bytes = integer_bytes;
        self.records[index].fields = fields;
        self.layouts[ty.0 as usize].size = size;
        self.layouts[ty.0 as usize].align = align;
    }

    // SysV passes a record in memory if a scalar member is unaligned.
    // Bit i means all members are aligned at byte offset i modulo 16.
    // An enclosing record can restore alignment or break it again.
    fn aligned_offsets(&self, mut ty: Ty) -> u16 {
        if self[ty].size == 0 {
            return u16::MAX;
        }
        // gcc classifies an array at the offset of its first element,
        // even when a packed element's stride changes the alignment.
        while let Kind::Array(element, _) = self[ty].kind {
            ty = element;
        }
        if let Kind::Struct(i) = self[ty].kind {
            return self.records[i].aligned_offsets;
        }
        match self[ty].align {
            1 => u16::MAX,
            2 => 0x5555,
            4 => 0x1111,
            8 => 0x0101,
            16 => 1,
            _ => unreachable!(),
        }
    }

    pub fn flexible(&self, ty: Ty) -> bool {
        matches!(self[ty].kind, Kind::Struct(i) if self.records[i].flexible)
    }

    // Keep byte positions until the outermost record is laid out. A
    // nested record can start halfway through its parent's eightbyte.
    pub fn integer_bytes(&self, mut ty: Ty) -> u16 {
        let size = self[ty].size;
        if size == 0 || size > 16 {
            return 0;
        }
        // Flatten arrays, including any number of length-one dimensions.
        while let Kind::Array(element, _) = self[ty].kind {
            ty = element;
        }
        ty = self.plain(ty);
        match self[ty].kind {
            Kind::Struct(i) => {
                let mask = self.records[i].integer_bytes;
                let stride = self[ty].size as usize;
                (0..size)
                    .step_by(stride)
                    .fold(0, |bits, i| bits | mask << i)
            }
            _ if ty.unqualified().floating() => 0,
            _ => ((1u32 << size) - 1) as u16,
        }
    }

    // A long double takes both eightbytes. Merge overlapping union
    // members in declaration order: INTEGER overrides X87, but a prior
    // X87/SSE conflict already forced the whole object into memory.
    fn extended_record(&self, fields: &[Field<'_>], integer_bytes: u16) -> [AbiClass; 2] {
        use AbiClass::*;
        let mut classes = [Empty; 2];
        for field in fields {
            let layout = self[field.ty];
            if layout.size == 0 {
                continue;
            }
            let mut ty = field.ty;
            while let Kind::Array(element, Some(1)) = self[ty].kind {
                ty = element;
            }
            let parts = match self[ty].kind {
                Kind::Struct(i) => self.records[i].classes,
                _ if ty.unqualified() == Ty::LONG_DOUBLE => [X87; 2],
                _ => classify(layout.size, self.integer_bytes(ty)),
            };
            for (dest, part) in classes
                .iter_mut()
                .skip(field.offset as usize / 8)
                .zip(parts)
            {
                *dest = match (*dest, part) {
                    (Memory, _) | (_, Memory) | (X87, Sse) | (Sse, X87) => return [Memory; 2],
                    (Integer, _) | (_, Integer) => Integer,
                    (Empty, other) | (other, Empty) => other,
                    (other, _) => other,
                };
            }
        }
        // Unnamed nonzero bit-fields have no Field entry.
        for (part, mask) in classes.iter_mut().zip(integer_bytes.to_le_bytes()) {
            if mask != 0 {
                *part = Integer;
            }
        }
        if classes.contains(&X87) && classes != [X87; 2] {
            return [Memory; 2];
        }
        classes
    }

    pub fn abi(&self, ty: Ty, pos: u32) -> Result<Abi, Error> {
        use AbiClass::*;
        let layout = self[ty];
        if matches!(layout.kind, Kind::Atomic(_, Width::Block(_))) {
            return Err(Error::at(pos, "cannot pass an atomic record by value"));
        }
        if layout.align > 16 {
            return Err(Error::at(
                pos,
                "cannot pass an over-aligned record by value",
            ));
        }
        let classes = if let Kind::Struct(i) = layout.kind {
            layout.complete_size(pos)?;
            if self.flexible(ty) {
                return Err(Error::at(
                    pos,
                    "cannot pass a record with a flexible array member by value",
                ));
            }
            self.records[i].classes
        } else if ty == Ty::LONG_DOUBLE {
            [X87; 2]
        } else if self.plain(ty).floating() {
            [Sse, Empty]
        } else {
            [Integer, Empty]
        };
        Ok(Abi {
            width: layout.width(),
            classes,
            align16: layout.align == 16,
        })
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

    pub fn add_member_names(
        &self,
        ty: Ty,
        names: &mut HashSet<&'a str>,
        pos: u32,
    ) -> Result<(), Error> {
        for field in self.fields(ty) {
            if field.name.is_empty() {
                self.add_member_names(field.ty, names, pos)?;
            } else if !names.insert(field.name) {
                return Err(Error::at(pos, format!("duplicate member '{}'", field.name)));
            }
        }
        Ok(())
    }

    // Anonymous members expose their names in the enclosing record, but
    // initializers must still visit each containing union in the path. The
    // member also gets the qualifiers of the records around it.
    pub fn find_field(
        &self,
        ty: Ty,
        name: &str,
        visit: &mut impl FnMut(u32, Quals),
    ) -> Option<Field<'a>> {
        for (i, &field) in self.fields(ty).iter().enumerate() {
            if field.name == name {
                visit(i as u32, Quals::NONE);
                return Some(field);
            }
            if field.name.is_empty() {
                if let Some(mut nested) = self.find_field(field.ty, name, visit) {
                    nested.offset += field.offset;
                    visit(i as u32, field.ty.quals());
                    return Some(nested);
                }
            }
        }
        None
    }

    pub fn field(
        &mut self,
        ty: Ty,
        mut quals: Quals,
        name: &str,
        pos: u32,
    ) -> Result<Field<'a>, Error> {
        if !matches!(self[ty].kind, Kind::Struct(_)) {
            return Err(Error::at(pos, "member access requires a struct"));
        }
        self[ty].complete_size(pos)?;
        let mut field = self
            .find_field(ty, name, &mut |_, outer| quals |= outer)
            .ok_or_else(|| {
                Error::at(pos, format!("no member named '{name}'"))
                    .ask(Question::Member(name.into(), ty))
            })?;
        field.ty = self.qualified(field.ty, quals);
        Ok(field)
    }
}

// INTEGER wins over SSE in each occupied eightbyte.
fn classify(size: u32, integer_bytes: u16) -> [AbiClass; 2] {
    use AbiClass::*;
    if size > 16 {
        return [Memory; 2];
    }
    let mut classes = integer_bytes
        .to_le_bytes()
        .map(|b| if b == 0 { Sse } else { Integer });
    if size <= 8 {
        classes[1] = Empty;
    }
    classes
}
