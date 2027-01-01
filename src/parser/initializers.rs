//! A brace pair sets the object that designators start from. A flat list of
//! stores serves both static data and automatic objects, whose initializers
//! may contain arbitrary expressions.

use super::*;

#[derive(Clone, Copy)]
struct Object {
    // Initialization ignores the qualifiers of the object itself.
    ty: Ty,
    offset: u32,
    width: Width,
}

struct Store {
    target: Object,
    value: Option<ExprId>, // None clears a previously initialized aggregate.
    pos: u32,
}

#[derive(Default)]
struct Initializer {
    // Each entry identifies the child selected within its parent. After
    // [1].a[2], the next initializer belongs to [1].a[3] if there is one.
    path: Vec<(Object, u32)>,
    unions: HashMap<(Ty, u32), u32>,
    stores: Vec<Store>,
    bound: u32,
    flexible: bool,
    height: u16,
    end: u32,
    range: Option<Range>,
}

/// A GNU C designator [first ... last]. Parse the initializer for the first
/// element, then repeat its stores for the others.
#[derive(Clone, Copy)]
struct Range {
    stores: usize,
    path: usize,
    first: Object,
    count: u32,
    pos: u32,
}

impl Initializer {
    fn clear(&mut self, target: Object, pos: u32) {
        if target.offset < self.end {
            self.stores.push(Store {
                target,
                value: None,
                pos,
            });
        }
    }
}

impl Parser<'_, '_> {
    pub(super) fn compound_literal(
        &mut self,
        ast: &mut Ast,
        ty: Ty,
        pos: u32,
    ) -> Result<ParsedExpr, Error> {
        if self.types.variably_modified(ty) {
            return Err(Error::at(pos, "variably modified compound literal"));
        }
        let bottom = self.pending_stmts.len();
        let (object, ty, height) = self.object(ast, None, ty, pos, self.scopes.is_empty(), 1)?;
        if matches!(object, Expr::Global(..)) {
            return self.object_node(ast, object, ty, 0);
        }
        // Initialize on each evaluation of the literal, not at the start of
        // the enclosing statement. The result is the object itself.
        let list = ast.add_stmt_list(&self.pending_stmts[bottom..]);
        self.pending_stmts.truncate(bottom);
        let local = ast.add_expr(object);
        let mut literal = self.object_node(ast, Expr::Sequence(list, local), ty, height + 2)?;
        literal.form = Form::PLACE.with(ty.quals());
        Ok(literal)
    }

    pub(super) fn object(
        &mut self,
        ast: &mut Ast,
        name: Option<Token>,
        mut ty: Ty,
        pos: u32,
        persistent: bool,
        align: u32,
    ) -> Result<(Expr, Ty, u16), Error> {
        let init = name.is_none() || self.eat(TokenKind::Assign)?;
        if init
            && self.tok.kind == TokenKind::StringLiteral
            && self.string_fits(ty, self.literal_element(self.tok))
        {
            // A standalone string can be the static object itself.
            let Kind::Array(element, count) = self.types[ty].kind else {
                unreachable!()
            };
            // Inferred bounds are unknown until the string has been read.
            if persistent {
                let layout = self.types[element];
                let long = count.is_none_or(|n| n >= 16 / layout.size);
                let align = align.max(if long { 16 } else { layout.align });
                self.data.align = self.data.align.max(align);
                let start = self.data.bytes.len().next_multiple_of(align as usize);
                self.data.bytes.resize(start, 0);
            }
            let (data, size) = self.string(count)?;
            if count.is_none() {
                let count = size / self.types[element].size;
                ty = self.types.array(element, Some(count), pos)?;
            }
            let width = Width::Block(size);
            let object = if persistent {
                Expr::Global(data, width)
            } else {
                let slot = self.reserve(size, self.types[ty].object_align().max(align), pos)?;
                let source = ast.add_expr(Expr::Global(data, width));
                self.local_store(ast, slot, width, source);
                Expr::Local(slot, width)
            };
            self.bind_object(name, ty, object)?;
            return Ok((object, ty, 0));
        }

        let inferred = init && matches!(self.types[ty].kind, Kind::Array(_, None));
        // GNU permits extra tail storage only on a top-level static
        // definition. Its declared type (and sizeof) stays unchanged.
        let flexible = init
            && persistent
            && name.is_some()
            && self.types.flexible(ty)
            && !self.types.is_union(ty);
        let mut object = if inferred || flexible {
            // The name is already in scope, even when the initializer will
            // determine the size. Neither sentinel is a legal object address.
            if persistent {
                Expr::Global(DataRef::Bytes(u32::MAX), Width::Block(0))
            } else {
                Expr::Local(Slot::MIN, Width::Block(0))
            }
        } else {
            self.allocate_object(ty, pos, persistent, init, align)?
        };
        let local = self.locals.len();
        self.bind_object(name, ty, object)?;
        if !init {
            return Ok((object, ty, 0));
        }

        // No other thread can see the object before it is initialized.
        let root = Object {
            ty: self.types.plain(ty),
            offset: 0,
            width: self.types[ty].width(),
        };
        let first_expr = ast.exprs_mut().len();
        let first_pointer = self.data.pointers.len();
        let first_byte = self.data.bytes.len();
        let mut list = Initializer {
            flexible,
            ..Initializer::default()
        };
        // The common scalar declaration needs no temporary vector allocation.
        let single = if self.tok.kind == TokenKind::LBrace {
            self.braces(ast, &mut list, root)?;
            None
        } else {
            Some(self.initializer_value(ast, &mut list, root, false, None)?)
        };
        if inferred {
            let Kind::Array(element, _) = self.types[ty].kind else {
                unreachable!()
            };
            if list.bound == 0 {
                return Err(Error::at(pos, "incomplete object type"));
            }
            ty = self.types.array(element, Some(list.bound), pos)?;
        }
        if inferred || flexible {
            object = if flexible {
                let layout = self.types[ty];
                let size = list.end.max(layout.size);
                let data =
                    self.allocate_static(size, layout.object_align().max(align), true, pos)?;
                Expr::Global(data, layout.width())
            } else {
                self.allocate_object(ty, pos, persistent, true, align)?
            };
            if let Some(token) = name {
                if self.scopes.is_empty() {
                    self.bind_object(Some(token), ty, object)?;
                } else {
                    let binding = &mut self.locals[local];
                    binding.ty = ty;
                    match object {
                        Expr::Local(slot, _) => binding.slot = slot,
                        Expr::Global(data, _) => binding.data = Some(data),
                        _ => unreachable!(),
                    }
                }
                for expr in &mut ast.exprs_mut()[first_expr..] {
                    if matches!(
                        expr,
                        Expr::Local(Slot::MIN, _) | Expr::Global(DataRef::Bytes(u32::MAX), _)
                    ) {
                        *expr = object;
                    }
                }
                if let Expr::Global(data, _) = object {
                    for (_, target, _) in &mut self.data.pointers[first_pointer..] {
                        if *target == DataRef::Bytes(u32::MAX) {
                            *target = data;
                        }
                    }
                }
            }
        }
        let stores = if single.is_some() {
            single.as_slice()
        } else {
            &list.stores
        };
        match object {
            Expr::Local(slot, _) => {
                let size = self.types[ty].size;
                let full_copy = stores.len() == 1 && stores[0].target.width == Width::Block(size);
                if stores.is_empty() || (matches!(root.width, Width::Block(_)) && !full_copy) {
                    self.pending_stmts
                        .push(ast.add_stmt(Stmt::Zero(slot, size)));
                }
                for store in stores {
                    let target = store.target;
                    let dest = slot + target.offset as Slot;
                    if let Some(value) = store.value {
                        self.local_store(ast, dest, target.width, value);
                    } else {
                        self.pending_stmts
                            .push(ast.add_stmt(Stmt::Zero(dest, self.types[target.ty].size)));
                    }
                }
            }
            Expr::Global(DataRef::Bytes(offset), _) => {
                self.static_stores(ast, offset, first_byte, first_pointer, stores)?
            }
            _ => unreachable!(),
        }
        Ok((object, ty, list.height))
    }

    pub(super) fn allocate_object(
        &mut self,
        ty: Ty,
        pos: u32,
        persistent: bool,
        initialized: bool,
        align: u32,
    ) -> Result<Expr, Error> {
        let layout = self.types[ty];
        let size = layout.complete_size(pos)?;
        let align = layout.object_align().max(align);
        if !persistent {
            return Ok(Expr::Local(self.reserve(size, align, pos)?, layout.width()));
        }
        let data = self.allocate_static(size, align, initialized, pos)?;
        Ok(Expr::Global(data, layout.width()))
    }

    fn allocate_static(
        &mut self,
        size: u32,
        align: u32,
        initialized: bool,
        pos: u32,
    ) -> Result<DataRef, Error> {
        self.data.align = self.data.align.max(align);
        let start = if initialized {
            self.data.bytes.len() as u32
        } else {
            self.data.bss
        };
        let offset = start.next_multiple_of(align);
        let end = offset
            .checked_add(size)
            .filter(|&n| n <= i32::MAX as u32)
            .ok_or_else(|| Error::at(pos, "static storage is too large"))?;
        let data = if initialized {
            // One sparse designator must not turn a tiny input into gigabytes
            // of initialized storage in the compiler and in the output file.
            if size > 64 << 20 {
                return Err(Error::at(pos, "initialized object exceeds 64 MiB"));
            }
            self.data.bytes.resize(end as usize, 0);
            DataRef::Bytes(offset)
        } else {
            self.data.bss = end;
            DataRef::Zero(offset)
        };
        Ok(data)
    }

    fn bind_object(&mut self, name: Option<Token>, ty: Ty, object: Expr) -> Result<(), Error> {
        let Some(token) = name else { return Ok(()) };
        match object {
            Expr::Local(slot, _) => self.add_local(token, slot, ty),
            Expr::Global(data, _) if self.scopes.is_empty() => {
                self.globals.insert(self.text(token), (ty, data));
                Ok(())
            }
            Expr::Global(data, _) => self.add_static(token, data, ty),
            _ => unreachable!(),
        }
    }

    pub(super) fn local_store(&mut self, ast: &mut Ast, dest: Slot, width: Width, value: ExprId) {
        let target = ast.add_expr(Expr::Local(dest, width));
        let assign = ast.add_expr(Expr::Assign(target, value, width));
        self.pending_stmts.push(ast.add_stmt(Stmt::Expr(assign)));
    }

    fn static_stores(
        &mut self,
        ast: &Ast,
        base: u32,
        first_byte: usize,
        literal_pointers: usize,
        stores: &[Store],
    ) -> Result<(), Error> {
        let first_pointer = self.data.pointers.len();
        let mut end = base;
        for store in stores {
            let target = store.target;
            let offset = base + target.offset;
            let size = match target.width {
                Width::Block(n) => n,
                _ => self.types[target.ty].size,
            };
            if offset < end && !matches!(target.width, Width::Bits(_)) {
                // A later designator can replace a pointer with zero, a new
                // address, or a different union member. Drop stale fixups.
                let mut i = first_pointer;
                while i < self.data.pointers.len() {
                    if (offset..offset + size).contains(&self.data.pointers[i].0) {
                        self.data.pointers.swap_remove(i);
                    } else {
                        i += 1;
                    }
                }
            }
            end = end.max(offset + size);
            let Some(value) = store.value else {
                self.data.bytes[offset as usize..(offset + size) as usize].fill(0);
                continue;
            };
            if let Width::Block(_) = target.width {
                // String and compound literals are fresh static objects. An
                // ordinary global variable is not a constant initializer.
                let Expr::Global(DataRef::Bytes(src), _) = ast.expr(value) else {
                    return Err(Error::at(
                        store.pos,
                        "global initializer must be a constant",
                    ));
                };
                if (src as usize) < first_byte {
                    return Err(Error::at(
                        store.pos,
                        "global initializer must be a constant",
                    ));
                }
                self.data
                    .bytes
                    .copy_within(src as usize..(src + size) as usize, offset as usize);
                for i in literal_pointers..first_pointer {
                    let (at, data, addend) = self.data.pointers[i];
                    if (src..src + size).contains(&at) {
                        self.data.pointers.push((offset + (at - src), data, addend));
                    }
                }
            } else {
                constants::initialize(ast, &mut self.data, offset, target.width, value, store.pos)?;
            }
        }
        Ok(())
    }

    // Any character type accepts a plain string. Wide ones need the exact
    // type of the elements.
    fn string_fits(&self, ty: Ty, element: Ty) -> bool {
        let Kind::Array(ty, _) = self.types[ty].kind else {
            return false;
        };
        match ty.unqualified() {
            Ty::CHAR | Ty::SCHAR | Ty::UCHAR => element == Ty::CHAR,
            ty => element == ty,
        }
    }

    fn braces(&mut self, ast: &mut Ast, list: &mut Initializer, root: Object) -> Result<(), Error> {
        self.enter()?;
        let pos = self.bump()?.start;
        let base = list.path.len();
        let aggregate = matches!(root.width, Width::Block(_));
        if aggregate {
            list.clear(root, pos);
        } else if self.tok.kind == TokenKind::RBrace && root.offset < list.end {
            // An empty initializer can override an earlier designation too.
            if matches!(root.width, Width::Bits(_)) {
                list.stores.push(Store {
                    target: root,
                    value: Some(ast.add_expr(Expr::Int(0))),
                    pos,
                });
            } else {
                list.clear(root, pos);
            }
        }
        let mut first = true;
        while !self.eat(TokenKind::RBrace)? {
            let pos = self.tok.start;
            let designated = matches!(self.tok.kind, TokenKind::Dot | TokenKind::LBracket);
            list.range = None;
            let target = if designated {
                list.path.truncate(base);
                self.designation(ast, list, root)?
            } else if first && !aggregate {
                root
            } else {
                let mut next = if first {
                    self.child(list, root, 0, pos)?
                } else {
                    None
                };
                while next.is_none() && list.path.len() > base {
                    let (parent, index) = list.path.pop().unwrap();
                    if !self.types.is_union(parent.ty) {
                        next = self.child(list, parent, index + 1, pos)?;
                    }
                }
                next.ok_or_else(|| Error::at(pos, "excess element in initializer"))?
            };
            let range = list.range.take();
            if self.tok.kind == TokenKind::LBrace {
                self.braces(ast, list, target)?;
            } else {
                let array = matches!(self.types[root.ty].kind, Kind::Array(..));
                let string_root = (first && !designated && array).then_some(root);
                let store = self.initializer_value(ast, list, target, true, string_root)?;
                let target = store.target;
                let size = match target.width {
                    Width::Block(n) => n,
                    _ => self.types[target.ty].size,
                };
                list.end = list.end.max(target.offset + size);
                list.stores.push(store);
            }
            if let Some(range) = range {
                self.repeat(ast, list, range)?;
            }
            first = false;
            if !self.eat(TokenKind::Comma)? || (aggregate && list.path.len() == base) {
                self.expect(TokenKind::RBrace, "'}'")?;
                break;
            }
        }
        list.path.truncate(base);
        self.depth -= 1;
        Ok(())
    }

    fn repeat(
        &self,
        ast: &Ast,
        list: &mut Initializer,
        Range {
            stores,
            path,
            first,
            count,
            pos,
        }: Range,
    ) -> Result<(), Error> {
        let size = self.types[first.ty].size;
        let added = list.stores.len() - stores;
        // GNU C evaluates the value once, and an initializer that is not
        // constant can have effects.
        let constant = |s: &Store| s.value.is_none_or(|id| constants::constant(ast, id));
        if !list.stores[stores..].iter().all(constant) {
            return Err(Error::at(
                pos,
                "an array range requires a constant initializer",
            ));
        }
        if added.saturating_mul(count as usize) > 1 << 20 {
            return Err(Error::at(pos, "array range is too large"));
        }
        let unions: Vec<_> = list
            .unions
            .iter()
            .filter(|((_, at), _)| (first.offset..first.offset + size).contains(at))
            .map(|(&key, &member)| (key, member))
            .collect();
        for i in 1..count {
            let shift = i * size;
            for &((ty, at), member) in &unions {
                list.unions.insert((ty, at + shift), member);
            }
            for store in stores..stores + added {
                let Store { target, value, pos } = list.stores[store];
                let offset = target.offset + shift;
                let target = Object { offset, ..target };
                list.stores.push(Store { target, value, pos });
            }
        }
        // Further members without a designator belong to the last element.
        for (parent, _) in &mut list.path[path..] {
            parent.offset += (count - 1) * size;
        }
        // A later designator can store into any of the elements again.
        list.end = list.end.max(first.offset + count * size);
        Ok(())
    }

    fn initializer_value(
        &mut self,
        ast: &mut Ast,
        list: &mut Initializer,
        mut target: Object,
        braced: bool,
        string_root: Option<Object>,
    ) -> Result<Store, Error> {
        let pos = self.tok.start;
        // A parenthesised string still initialises the entire array. Carry
        // this through parsing so we never have to rewind the token stream.
        let value = self.assignment(ast)?;
        let literal = match self.types[value.ty].kind {
            Kind::Array(element, _) if value.form == Form::STRING => Some(element),
            _ => None,
        };
        let fits = |parser: &Self, ty| literal.is_some_and(|e| parser.string_fits(ty, e));
        if let Some(root) = string_root.filter(|root| fits(self, root.ty)) {
            list.path.pop();
            target = root;
        }
        // Without inner braces each value consumes the next subobject that
        // can accept it. A struct expression or a string consumes a whole one.
        while braced
            && matches!(target.width, Width::Block(_))
            && !fits(self, target.ty)
            && !(target.ty == value.ty && matches!(self.types[target.ty].kind, Kind::Struct(_)))
        {
            target = self
                .child(list, target, 0, pos)?
                .ok_or_else(|| Error::at(pos, "excess element in initializer"))?;
        }
        let id = if let Kind::Array(element, count) = self.types[target.ty].kind {
            if !fits(self, target.ty) {
                return Err(Error::at(
                    pos,
                    "array initializer must be a brace list or string literal",
                ));
            }
            let unit = self.types[element].size;
            let len = self.types[value.ty].size / unit;
            let size = if let Some(count) = count {
                if len - 1 > count {
                    return Err(Error::at(pos, "string is too long for char array"));
                }
                list.clear(target, pos);
                len.min(count)
            } else {
                list.bound = len;
                len
            };
            target.width = Width::Block(size * unit);
            value.id
        } else {
            let value = self.convert(ast, target.ty, value, pos)?;
            list.height = list.height.max(value.height);
            value.id
        };
        Ok(Store {
            target,
            value: Some(id),
            pos,
        })
    }

    fn designation(
        &mut self,
        ast: &mut Ast,
        list: &mut Initializer,
        mut target: Object,
    ) -> Result<Object, Error> {
        loop {
            let pos = self.tok.start;
            let index = if self.eat(TokenKind::Dot)? {
                if self.tok.kind != TokenKind::Ident {
                    return Err(self.unexpected("a member name"));
                }
                let token = self.bump()?;
                let name = self.text(token);
                if !matches!(self.types[target.ty].kind, Kind::Struct(_)) {
                    return Err(Error::at(
                        pos,
                        "member designator requires a struct or union",
                    ));
                }
                let mut path = Vec::new();
                self.types
                    .find_field(target.ty, name, &mut |i, _| path.push(i))
                    .ok_or_else(|| {
                        Error::at(token.start, format!("no member named '{name}'"))
                            .ask(Question::Member(name.into(), target.ty))
                    })?;
                for index in path.into_iter().rev() {
                    target = self.child(list, target, index, pos)?.unwrap();
                }
                continue;
            } else if self.eat(TokenKind::LBracket)? {
                if !matches!(self.types[target.ty].kind, Kind::Array(..)) {
                    return Err(Error::at(pos, "index designator requires an array"));
                }
                let index = self.designated_index(ast, pos)?;
                let last = if self.eat(TokenKind::Ellipsis)? {
                    Some(self.designated_index(ast, pos)?)
                } else {
                    None
                };
                self.expect(TokenKind::RBracket, "']'")?;
                if let Some(last) = last {
                    target = self.range(list, target, index, last, pos)?;
                    continue;
                }
                index
            } else {
                break;
            };
            target = self
                .child(list, target, index, pos)?
                .ok_or_else(|| Error::at(pos, "array designator is out of bounds"))?;
        }
        self.expect(TokenKind::Assign, "'='")?;
        Ok(target)
    }

    fn designated_index(&mut self, ast: &mut Ast, pos: u32) -> Result<u32, Error> {
        let start = self.tok.start;
        let expr = self.assignment(ast)?;
        let index = constants::integer(ast, expr.id)
            .filter(|&n| expr.ty.integer() && n >= 0)
            .ok_or_else(|| {
                Error::at(
                    start,
                    "array designator must be a nonnegative integer constant",
                )
            })?;
        u32::try_from(index).map_err(|_| Error::at(pos, "array designator is out of bounds"))
    }

    fn range(
        &self,
        list: &mut Initializer,
        array: Object,
        first: u32,
        last: u32,
        pos: u32,
    ) -> Result<Object, Error> {
        if last < first {
            return Err(Error::at(pos, "empty array range"));
        }
        if list.range.is_some() {
            return Err(Error::at(
                pos,
                "only one array range per designation is supported",
            ));
        }
        let stores = list.stores.len();
        let bounds = || Error::at(pos, "array designator is out of bounds");
        self.child(list, array, last, pos)?.ok_or_else(bounds)?;
        let (_, next) = list.path.pop().expect("selected element");
        let object = self.child(list, array, first, pos)?.ok_or_else(bounds)?;
        list.path.last_mut().expect("selected element").1 = next;
        list.range = Some(Range {
            stores,
            path: list.path.len(),
            first: object,
            count: last - first + 1,
            pos,
        });
        Ok(object)
    }

    fn child(
        &self,
        list: &mut Initializer,
        parent: Object,
        index: u32,
        pos: u32,
    ) -> Result<Option<Object>, Error> {
        let object = match self.types[parent.ty].kind {
            Kind::Array(ty, count) => {
                let layout = self.types[ty];
                if let Some(count) = count {
                    if index >= count {
                        return Ok(None);
                    }
                } else {
                    if index >= (i32::MAX as u32 - parent.offset) / layout.size {
                        return Err(Error::at(pos, "array is too large"));
                    }
                    list.bound = list.bound.max(index + 1);
                }
                Object {
                    ty: self.types.plain(ty),
                    offset: parent.offset + index * layout.size,
                    width: layout.width(),
                }
            }
            Kind::Struct(_) => {
                let Some(field) = self.types.fields(parent.ty).get(index as usize) else {
                    return Ok(None);
                };
                match self.types[field.ty].kind {
                    Kind::Array(_, None) if !list.flexible || !list.path.is_empty() => {
                        return Err(Error::at(pos, "cannot initialize a flexible array member"));
                    }
                    Kind::Array(_, Some(0)) => {
                        return Err(Error::at(
                            pos,
                            "cannot initialize a zero-length array member",
                        ));
                    }
                    _ => {}
                }
                if self.types.is_union(parent.ty)
                    && list.unions.insert((parent.ty, parent.offset), index) != Some(index)
                {
                    list.clear(parent, pos);
                }
                Object {
                    ty: self.types.plain(field.ty),
                    offset: parent.offset + field.offset,
                    width: field.width(&self.types),
                }
            }
            _ => return Ok(None),
        };
        list.path.push((parent, index));
        Ok(Some(object))
    }
}
