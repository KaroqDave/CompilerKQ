//! Type specifiers, declarators and the layout of local and static objects.

use super::*;

// Read from the name outwards, then apply in reverse: *a[3] is an array
// of pointers, whereas (*a)[3] is a pointer to an array.
enum Derived {
    Pointer,
    Array(u32, u32),
}

impl<'a> Parser<'a> {
    pub fn next_function(&mut self, ast: &mut Ast) -> Result<Option<Function>, Error> {
        loop {
            ast.clear();
            if self.tok.kind == TokenKind::Eof {
                return Ok(None);
            }
            let external = self.eat(TokenKind::KwExtern)?;
            match self.tok.kind {
                TokenKind::KwVoid => {
                    return Err(Error::at(
                        self.tok.start,
                        "functions returning 'void' are not supported yet",
                    ));
                }
                _ if !self.starts_type() => return Err(self.unexpected("a function")),
                _ => {}
            }
            let base = self.specifier(ast)?;
            if self.tag_only(base)? {
                continue;
            }
            let mut first = true;
            loop {
                let (name_tok, ty) = self.named(ast, base)?;
                let name = self.text(name_tok);
                if let Some(&(previous, _)) = self.globals.get(name) {
                    // A repeated tentative definition names the same object.
                    if previous != ty || self.tok.kind == TokenKind::LParen {
                        return Err(Error::at(
                            name_tok.start,
                            format!("conflicting types for '{name}'"),
                        ));
                    }
                    if matches!(self.globals[name].1, DataRef::External(_))
                        && (!external || self.tok.kind == TokenKind::Assign)
                    {
                        self.global(ast, name_tok, ty)?;
                    } else if !matches!(self.tok.kind, TokenKind::Semi | TokenKind::Comma) {
                        return Err(Error::at(
                            name_tok.start,
                            format!("redefinition of '{name}'"),
                        ));
                    }
                } else if first && self.eat(TokenKind::LParen)? {
                    if let Some(function) = self.function(ast, name_tok, ty)? {
                        return Ok(Some(function));
                    }
                    break;
                } else {
                    if self.func_ids.contains_key(name) {
                        return Err(Error::at(
                            name_tok.start,
                            format!("'{name}' is already a function"),
                        ));
                    }
                    if external && self.tok.kind != TokenKind::Assign {
                        let index = self.externs.len() as u32;
                        self.externs.push(name);
                        self.globals.insert(name, (ty, DataRef::External(index)));
                    } else {
                        self.global(ast, name_tok, ty)?;
                    }
                }
                if !self.eat(TokenKind::Comma)? {
                    self.expect(TokenKind::Semi, "';'")?;
                    break;
                }
                first = false;
            }
        }
    }

    fn function(
        &mut self,
        ast: &mut Ast,
        token: Token,
        result: Ty,
    ) -> Result<Option<Function>, Error> {
        let name = self.text(token);
        if !result.integer() && !matches!(self.types[result].kind, Kind::Pointer(_)) {
            return Err(Error::at(
                token.start,
                "functions must return a scalar type",
            ));
        }
        if name == "main" && result != Ty::INT {
            return Err(Error::at(token.start, "'main' must return 'int'"));
        }
        self.frame_max = 0;
        self.push_scope();
        let mut params = Vec::new();
        let mut registers = Vec::new();
        let mut variadic = false;
        if self.eat(TokenKind::KwVoid)? {
            self.expect(TokenKind::RParen, "')'")?;
        } else if !self.eat(TokenKind::RParen)? {
            loop {
                let pos = self.tok.start;
                if !self.starts_type() {
                    return Err(self.unexpected("a parameter type"));
                }
                let base = self.specifier(ast)?;
                let (param, ty) = self.declarator(ast, base)?;
                let ty = self.types.decay(ty);
                if matches!(self.types[ty].kind, Kind::Struct(_)) {
                    return Err(Error::at(
                        pos,
                        "passing structs by value is not supported yet",
                    ));
                }
                let index = params.len();
                let slot = if index < REGISTER_ARGS as usize {
                    let slot = self.new_slot(ty, pos)?;
                    registers.push((slot, self.types[ty].width()));
                    slot
                } else {
                    let offset = 16 + 8 * (index - REGISTER_ARGS as usize);
                    Slot::try_from(offset).map_err(|_| Error::at(pos, "too many parameters"))?
                };
                if let Some(param) = param {
                    self.add_local(param, slot, ty)?;
                }
                params.push(ty);
                if !self.eat(TokenKind::Comma)? {
                    break;
                }
                if self.eat(TokenKind::Ellipsis)? {
                    variadic = true;
                    break;
                }
            }
            self.expect(TokenKind::RParen, "')'")?;
        }
        if name == "main" && !params.is_empty() {
            return Err(Error::at(
                token.start,
                "parameters of 'main' are not supported yet",
            ));
        }
        let id = if let Some(&id) = self.func_ids.get(name) {
            let old = &self.funcs[id.0 as usize];
            if old.params.len() != params.len() {
                return Err(Error::at(
                    token.start,
                    format!(
                        "conflicting declarations of '{name}': {} here, {} before",
                        plural(params.len(), "parameter"),
                        plural(old.params.len(), "parameter")
                    ),
                ));
            }
            if old.params != params || old.result != result || old.variadic != variadic {
                return Err(Error::at(
                    token.start,
                    format!("conflicting types for '{name}'"),
                ));
            }
            id
        } else {
            let id = FuncId(self.funcs.len() as u32);
            self.funcs.push(FuncInfo {
                params,
                result,
                defined: false,
                variadic,
                called: false,
            });
            self.func_ids.insert(name, id);
            id
        };
        if self.eat(TokenKind::Semi)? {
            self.pop_scope();
            return Ok(None);
        }
        if variadic {
            return Err(Error::at(
                token.start,
                "variadic function definitions are not supported yet",
            ));
        }
        self.expect(TokenKind::LBrace, "'{' or ';'")?;
        let info = &mut self.funcs[id.0 as usize];
        if info.defined {
            return Err(Error::at(token.start, format!("redefinition of '{name}'")));
        }
        info.defined = true;
        self.return_ty = result;
        let body = self.block_items(ast)?;
        self.pop_scope();
        Ok(Some(Function {
            id,
            is_main: name == "main",
            params: registers,
            frame_size: self.frame_max.next_multiple_of(16),
            body,
        }))
    }

    fn tag_only(&mut self, ty: Ty) -> Result<bool, Error> {
        Ok(matches!(self.types[ty].kind, Kind::Struct(_)) && self.eat(TokenKind::Semi)?)
    }

    fn specifier(&mut self, ast: &mut Ast) -> Result<Ty, Error> {
        match self.tok.kind {
            TokenKind::KwInt => {
                self.bump()?;
                Ok(Ty::INT)
            }
            TokenKind::KwChar => {
                self.bump()?;
                Ok(Ty::CHAR)
            }
            TokenKind::KwStruct => {
                self.enter()?;
                let ty = self.struct_specifier(ast)?;
                self.depth -= 1;
                Ok(ty)
            }
            _ => Err(self.unexpected("a type")),
        }
    }

    fn struct_specifier(&mut self, ast: &mut Ast) -> Result<Ty, Error> {
        let pos = self.bump()?.start;
        let ty = if self.tok.kind == TokenKind::Ident {
            let tag = self.bump()?;
            let name = self.text(tag);
            let start = if matches!(self.tok.kind, TokenKind::LBrace | TokenKind::Semi) {
                self.scopes.last().map_or(0, |scope| scope.tags_len)
            } else {
                0
            };
            match self.tags[start..].iter().rev().find(|(n, _)| *n == name) {
                Some(&(_, ty)) => ty,
                None => {
                    let ty = self.types.new_struct();
                    self.tags.push((name, ty));
                    ty
                }
            }
        } else {
            if self.tok.kind != TokenKind::LBrace {
                return Err(self.unexpected("a struct name or '{'"));
            }
            self.types.new_struct()
        };
        if self.tok.kind != TokenKind::LBrace {
            return Ok(ty);
        }
        if self.types[ty].size != 0 || self.defining.contains(&ty) {
            return Err(Error::at(pos, "redefinition of struct"));
        }
        self.defining.push(ty);
        self.bump()?;
        let mut fields: Vec<Field<'a>> = Vec::new();
        let mut size = 0u32;
        let mut align = 1;
        while !self.eat(TokenKind::RBrace)? {
            let base = self.specifier(ast)?;
            loop {
                let (member, field_ty) = self.named(ast, base)?;
                let name = self.text(member);
                if fields.iter().any(|f| f.name == name) {
                    return Err(Error::at(
                        member.start,
                        format!("duplicate member '{name}'"),
                    ));
                }
                let layout = self.types[field_ty];
                let offset = size.next_multiple_of(layout.align);
                size = offset + layout.complete_size(member.start)?;
                align = align.max(layout.align);
                if size > i32::MAX as u32 - (align - 1) {
                    return Err(Error::at(member.start, "struct is too large"));
                }
                fields.push(Field {
                    name,
                    ty: field_ty,
                    offset,
                });
                if !self.eat(TokenKind::Comma)? {
                    break;
                }
            }
            self.expect(TokenKind::Semi, "';'")?;
        }
        if fields.is_empty() {
            return Err(Error::at(pos, "a struct must have at least one member"));
        }
        self.defining.pop();
        self.types
            .define_struct(ty, fields, size.next_multiple_of(align), align);
        Ok(ty)
    }

    fn named(&mut self, ast: &mut Ast, base: Ty) -> Result<(Token, Ty), Error> {
        let (name, ty) = self.declarator(ast, base)?;
        Ok((name.ok_or_else(|| self.unexpected("a variable name"))?, ty))
    }

    fn declarator(&mut self, ast: &mut Ast, mut ty: Ty) -> Result<(Option<Token>, Ty), Error> {
        let mut parts = Vec::new();
        let name = self.declarator_parts(ast, &mut parts)?;
        for part in parts.into_iter().rev() {
            ty = match part {
                Derived::Pointer => self.types.pointer(ty),
                Derived::Array(count, pos) => self.types.array(ty, count, pos)?,
            };
        }
        Ok((name, ty))
    }

    fn declarator_parts(
        &mut self,
        ast: &mut Ast,
        parts: &mut Vec<Derived>,
    ) -> Result<Option<Token>, Error> {
        let mut stars = 0;
        while self.eat(TokenKind::Star)? {
            stars += 1;
        }
        let name = if self.eat(TokenKind::LParen)? {
            self.enter()?;
            let name = self.declarator_parts(ast, parts)?;
            self.expect(TokenKind::RParen, "')'")?;
            self.depth -= 1;
            if self.tok.kind == TokenKind::LParen {
                return Err(Error::at(
                    self.tok.start,
                    "function pointers are not supported yet",
                ));
            }
            name
        } else if self.tok.kind == TokenKind::Ident {
            Some(self.bump()?)
        } else {
            None
        };
        while self.eat(TokenKind::LBracket)? {
            let pos = self.tok.start;
            let count = if self.tok.kind == TokenKind::RBracket {
                0
            } else {
                let bound = self.assignment(ast)?;
                match constants::integer(ast, bound.id) {
                    Some(n) if n > 0 => n as u32,
                    _ => {
                        return Err(Error::at(
                            pos,
                            "array bound must be a positive integer constant",
                        ));
                    }
                }
            };
            self.expect(TokenKind::RBracket, "']'")?;
            parts.push(Derived::Array(count, pos));
        }
        parts.extend((0..stars).map(|_| Derived::Pointer));
        Ok(name)
    }

    pub(super) fn declaration(&mut self, ast: &mut Ast) -> Result<StmtId, Error> {
        let base = self.specifier(ast)?;
        if self.tag_only(base)? {
            return Ok(ast.add_stmt(Stmt::Empty));
        }
        let bottom = self.pending_stmts.len();
        loop {
            let (token, mut ty) = self.named(ast, base)?;
            if self.tok.kind == TokenKind::LParen {
                return Err(Error::at(
                    token.start,
                    "function declarations inside a function are not supported yet",
                ));
            }
            let init = self.eat(TokenKind::Assign)?;
            let pos = self.tok.start;
            let literal = self.array_init(&mut ty, init, pos)?;
            let slot = self.new_slot(ty, token.start)?;
            self.add_local(token, slot, ty)?;
            if init {
                let width = self.types[ty].width();
                let value = if let Some(data) = literal {
                    ast.add_expr(Expr::Global(data, width))
                } else {
                    let expr = self.assignment(ast)?;
                    self.convert(ast, ty, expr, pos)?.id
                };
                let target = ast.add_expr(Expr::Local(slot, width));
                let assign = ast.add_expr(Expr::Assign(target, value));
                self.pending_stmts.push(ast.add_stmt(Stmt::Expr(assign)));
            }
            if !self.eat(TokenKind::Comma)? {
                break;
            }
        }
        self.expect(TokenKind::Semi, "';'")?;
        let stmt = match self.pending_stmts[bottom..] {
            [] => ast.add_stmt(Stmt::Empty),
            [only] => only,
            ref several => {
                let list = ast.add_stmt_list(several);
                ast.add_stmt(Stmt::Block(list))
            }
        };
        self.pending_stmts.truncate(bottom);
        Ok(stmt)
    }

    fn global(&mut self, ast: &mut Ast, token: Token, mut ty: Ty) -> Result<(), Error> {
        let name = self.text(token);
        let init = self.eat(TokenKind::Assign)?;
        let pos = self.tok.start;
        if let Some(data) = self.array_init(&mut ty, init, pos)? {
            self.globals.insert(name, (ty, data));
            return Ok(());
        }
        let layout = self.types[ty];
        let size = layout.complete_size(token.start)?;
        let offset = if init {
            self.data.bytes.len() as u32
        } else {
            self.data.bss
        };
        let offset = offset.next_multiple_of(layout.align);
        let end = offset
            .checked_add(size)
            .filter(|&n| n <= i32::MAX as u32)
            .ok_or_else(|| Error::at(token.start, "static storage is too large"))?;
        if !init {
            self.data.bss = end;
            self.globals.insert(name, (ty, DataRef::Zero(offset)));
            return Ok(());
        }
        if matches!(layout.kind, Kind::Struct(_)) {
            return Err(Error::at(
                pos,
                "global struct initializers are not supported yet",
            ));
        }
        self.data.bytes.resize(end as usize, 0);
        self.globals.insert(name, (ty, DataRef::Bytes(offset)));
        let expr = self.assignment(ast)?;
        let value = self.convert(ast, ty, expr, pos)?;
        constants::initialize(ast, &mut self.data, offset, layout.width(), value.id, pos)
    }

    fn array_init(&mut self, ty: &mut Ty, init: bool, pos: u32) -> Result<Option<DataRef>, Error> {
        let Kind::Array(element, count) = self.types[*ty].kind else {
            return Ok(None);
        };
        if !init {
            return Ok(None);
        }
        if element != Ty::CHAR || self.tok.kind != TokenKind::StringLiteral {
            return Err(Error::at(
                pos,
                "only string initializers for char arrays are supported yet",
            ));
        }
        let (data, len) = self.string(count)?;
        if count == 0 {
            *ty = self.types.array(element, len, pos)?;
        }
        Ok(Some(data))
    }

    pub(super) fn string(&mut self, count: u32) -> Result<(DataRef, u32), Error> {
        let pos = self.tok.start;
        let start = self.data.bytes.len();
        while self.tok.kind == TokenKind::StringLiteral {
            let token = self.bump()?;
            decode_literal(self.src, token, |byte| self.data.bytes.push(byte))?;
        }
        let len = self.data.bytes.len() - start;
        // An explicitly sized char array may omit just the trailing NUL.
        let size = if count == 0 { len + 1 } else { count as usize };
        if len > size {
            return Err(Error::at(pos, "string is too long for char array"));
        }
        if start + size > i32::MAX as usize {
            return Err(Error::at(pos, "static storage is too large"));
        }
        // Unlike uninitialized arrays, a padded string occupies file space.
        // Bound expansion independently of the length of the source literal.
        if size - len > 64 << 20 {
            return Err(Error::at(pos, "string padding exceeds 64 MiB"));
        }
        self.data.bytes.resize(start + size, 0);
        Ok((DataRef::Bytes(start as u32), size as u32))
    }
}
