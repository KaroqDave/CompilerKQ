//! Objects with thread storage duration. Each is a symbol whose address is
//! computed at run time, and every use dereferences that address.

use super::{ObjectSymbol, Parser};
use crate::ast::{Ast, DataRef, Expr, Width};
use crate::diag::Error;
use crate::lexer::{Token, TokenKind};
use crate::types::{Kind, Ty};

impl Parser<'_, '_> {
    /// A use of a declared object with static or thread storage.
    pub(super) fn stored(&self, ast: &mut Ast, data: DataRef, width: Width) -> Expr {
        match data {
            DataRef::Thread(symbol) => Expr::Deref(ast.add_expr(Expr::Thread(symbol)), width),
            _ => Expr::Global(data, width),
        }
    }

    /// Every declaration of an object must agree on its storage.
    pub(super) fn check_thread(&self, token: Token, thread: bool) -> Result<(), Error> {
        let name = self.text(token);
        match self.globals.get(name) {
            Some(&(_, data)) if matches!(data, DataRef::Thread(_)) != thread => Err(Error::at(
                token.start,
                format!("'{name}' is not thread-local in every declaration"),
            )),
            _ => Ok(()),
        }
    }

    pub(super) fn thread_definition(&self, name: &str) -> Option<u32> {
        match self.globals.get(name)?.1 {
            DataRef::Thread(i) => self.symbols[i as usize].thread.map(|(offset, _)| offset),
            _ => None,
        }
    }

    /// Parses the initializer of a file-scope object declared before.
    pub(super) fn thread_global(
        &mut self,
        ast: &mut Ast,
        token: Token,
        align: u32,
    ) -> Result<(), Error> {
        let name = self.text(token);
        let (ty, DataRef::Thread(symbol)) = self.globals[name] else {
            unreachable!("declared thread-local")
        };
        if self.thread_definition(name).is_some() {
            return Err(Error::at(token.start, format!("redefinition of '{name}'")));
        }
        let ty = self.thread_object(ast, symbol, ty, token.start, align)?;
        self.globals.insert(name, (ty, DataRef::Thread(symbol)));
        Ok(())
    }

    /// Only the function can name a static object in its body, so its
    /// symbol has no entry among the globals.
    pub(super) fn thread_static(
        &mut self,
        ast: &mut Ast,
        token: Token,
        ty: Ty,
        align: u32,
    ) -> Result<(), Error> {
        let symbol = self.symbols.len() as u32;
        self.symbols.push(ObjectSymbol {
            name: self.text(token),
            tentative: None,
            thread: None,
            local: true,
        });
        let local = self.locals.len();
        self.add_static(token, DataRef::Thread(symbol), ty)?;
        let ty = self.thread_object(ast, symbol, ty, token.start, align)?;
        self.locals[local].ty = ty;
        Ok(())
    }

    /// Reserves the storage and returns the type, which an initializer can
    /// complete.
    fn thread_object(
        &mut self,
        ast: &mut Ast,
        symbol: u32,
        mut ty: Ty,
        pos: u32,
        align: u32,
    ) -> Result<Ty, Error> {
        let first_pointer = self.data.pointers.len();
        let mut source = None;
        if self.eat(TokenKind::Assign)? {
            let (object, complete, _) = self.object(ast, None, ty, pos, true, 1)?;
            ty = complete;
            let Expr::Global(DataRef::Bytes(at), _) = object else {
                unreachable!("initialized static object")
            };
            source = Some(at);
        }
        let (offset, size) = self.reserve_thread(symbol, ty, pos, align)?;
        let Some(at) = source else { return Ok(ty) };
        // Initializers write to static storage. Move the object over, and
        // leave only what it points to, such as strings.
        let data = &mut self.data;
        let range = at as usize..(at + size) as usize;
        data.thread.bytes[offset as usize..].copy_from_slice(&data.bytes[range.clone()]);
        for pointer in data.pointers.split_off(first_pointer) {
            let (place, target, addend) = pointer;
            if range.contains(&(place as usize)) {
                let place = place - at + offset;
                data.thread.pointers.push((place, target, addend));
            } else {
                data.pointers.push(pointer);
            }
        }
        if data.bytes.len() == range.end {
            data.bytes.truncate(range.start);
        } else {
            data.bytes[range].fill(0);
        }
        Ok(ty)
    }

    fn reserve_thread(
        &mut self,
        symbol: u32,
        ty: Ty,
        pos: u32,
        align: u32,
    ) -> Result<(u32, u32), Error> {
        let layout = self.types[ty];
        let size = layout.complete_size(pos)?;
        let align = layout.object_align().max(align);
        let thread = &mut self.data.thread;
        let offset = (thread.bytes.len() as u32).next_multiple_of(align);
        // Zeros take space in the file too, unlike those of static objects.
        if size > 64 << 20 || offset > (i32::MAX as u32) - size {
            return Err(Error::at(pos, "thread-local storage is too large"));
        }
        thread.align = thread.align.max(align);
        thread.bytes.resize((offset + size) as usize, 0);
        self.symbols[symbol as usize].thread = Some((offset, size));
        Ok((offset, size))
    }

    /// Like `finish_tentatives`, for one thread-local object.
    pub(super) fn finish_thread(&mut self, symbol: u32, pos: u32) -> Result<(), Error> {
        let ObjectSymbol { name, thread, .. } = self.symbols[symbol as usize];
        if thread.is_some() {
            return Ok(());
        }
        let mut ty = self.globals[name].0;
        if let Kind::Array(element, None) = self.types[ty].kind {
            ty = self.types.array(element, Some(1), pos)?;
        }
        let align = self.alignments.get(name).copied().unwrap_or(1);
        self.reserve_thread(symbol, ty, pos, align)?;
        Ok(())
    }
}
