//! Writes x86-64 ELF relocatable objects for either linker. Section
//! symbols cover unnamed data (notably string literals) as well as globals.

use std::ops::Range;

use crate::ast::{Data, DataRef, FuncId};
use crate::diag::Error;
use crate::dwarf;

const ET_REL: u16 = 1;
const EM_X86_64: u16 = 62;
const EHDR_SIZE: u16 = 64;
const SHDR_SIZE: u16 = 64;
const SYM_SIZE: usize = 24;
const RELA_SIZE: usize = 24;

const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;
const SHF_WRITE: u64 = 1;
const SHF_ALLOC: u64 = 2;
const SHF_EXECINSTR: u64 = 4;
const SHF_INFO_LINK: u64 = 0x40;
const SHF_TLS: u64 = 0x400;

// The first three sections have matching local symbols at the same indices.
const UNDEF: u16 = 0;
const TEXT: u16 = 1;
const DATA: u16 = 2;
const BSS: u16 = 3;
const SYMTAB: u16 = 6;
const STRTAB: u16 = 7;
const SHSTRTAB: u16 = 8;
// Only present in objects that define thread-local storage.
const TDATA: u16 = 10;
const FIRST_GLOBAL: u32 = 4;

const STB_GLOBAL: u8 = 1 << 4;
const STT_OBJECT: u8 = 1;
const STT_FUNC: u8 = 2;
const STT_SECTION: u8 = 3;
const STT_TLS: u8 = 6;
const R_X86_64_64: u32 = 1;
const R_X86_64_PLT32: u32 = 4;
const R_X86_64_32: u32 = 10;
const R_X86_64_GOTTPOFF: u32 = 22;

#[allow(clippy::too_many_arguments)]
pub fn relocatable(
    code: Vec<u8>,
    functions: &[Option<Range<usize>>],
    calls: &[(usize, FuncId)],
    addresses: &[(usize, DataRef)],
    data: Data,
    names: &[&str],
    globals: &[(&str, DataRef, u32)],
    lines: Option<&dwarf::Lines>,
) -> Result<Vec<u8>, Error> {
    // A header may declare hundreds of names. Only definitions and actual
    // references belong in the symbol table. Mark references first, then
    // replace each mark with its ELF symbol index in declaration order.
    let mut indices = vec![0; names.len() + globals.len()];
    for &(_, func) in calls {
        indices[func.0 as usize] = 1;
    }
    for target in addresses
        .iter()
        .map(|&(_, target)| target)
        .chain(data.pointers.iter().map(|&(_, target, _)| target))
        .chain(data.thread.pointers.iter().map(|&(_, target, _)| target))
    {
        match target {
            DataRef::Symbol(i) | DataRef::Thread(i) => indices[names.len() + i as usize] = 1,
            DataRef::Function(id) => indices[id.0 as usize] = 1,
            _ => {}
        }
    }
    let funcs = names.iter().enumerate().map(|(i, &name)| {
        let range = functions.get(i).and_then(Option::as_ref);
        let (section, value, size) = match range {
            Some(r) => (TEXT, r.start, r.len()),
            None => (UNDEF, 0, 0),
        };
        (name, STT_FUNC, section, value, size)
    });
    let objects = globals.iter().map(|&(name, target, size)| {
        let (kind, section, value, size) = match target {
            DataRef::Bytes(at) => (STT_OBJECT, DATA, at, size),
            DataRef::Zero(at) => (STT_OBJECT, BSS, at, size),
            DataRef::Symbol(_) => (STT_OBJECT, UNDEF, 0, 0),
            DataRef::ThreadBytes(at) => (STT_TLS, TDATA, at, size),
            DataRef::Thread(_) => (STT_TLS, UNDEF, 0, 0),
            DataRef::Function(_) | DataRef::Label(_) => unreachable!("object symbol"),
        };
        (name, kind, section, value as usize, size as usize)
    });
    let symbols = funcs.chain(objects);
    let debug = lines
        .filter(|_| !code.is_empty())
        .map(|lines| dwarf::sections(lines, functions, names, &data.internal, code.len()));
    // ELF requires every STB_LOCAL symbol to precede every STB_GLOBAL.
    let mut count = FIRST_GLOBAL + if debug.is_some() { 2 } else { 0 };
    let mut first_global = count;
    let mut string_size = 1usize;
    let order = [true, false].into_iter().flat_map(|local| {
        let internal = &data.internal;
        symbols
            .clone()
            .enumerate()
            .filter(move |(i, _)| internal.contains(i) == local)
    });
    for (i, (name, _, section, _, _)) in order.clone() {
        if section != UNDEF || indices[i] != 0 {
            indices[i] = count;
            count += 1;
            first_global += u32::from(data.internal.contains(&i));
            string_size += name.len() + 1;
        }
    }
    if string_size > u32::MAX as usize {
        return Err(Error::global(
            "symbol names exceed the ELF string table limit",
        ));
    }

    let mut sections = Vec::with_capacity(17);
    sections.extend([
        Section::default(),
        Section::new(
            ".text",
            SHT_PROGBITS,
            SHF_ALLOC | SHF_EXECINSTR,
            1,
            code.len(),
        ),
        Section::new(
            ".data",
            SHT_PROGBITS,
            SHF_ALLOC | SHF_WRITE,
            data.align.max(16) as usize,
            data.bytes.len(),
        ),
        Section::new(
            ".bss",
            SHT_NOBITS,
            SHF_ALLOC | SHF_WRITE,
            data.align.max(16) as usize,
            data.bss as usize,
        ),
        Section::relocations(".rela.text", TEXT, calls.len() + addresses.len()),
        Section::relocations(".rela.data", DATA, data.pointers.len()),
        Section {
            link: STRTAB,
            info: first_global,
            entry_size: SYM_SIZE,
            ..Section::new(".symtab", SHT_SYMTAB, 0, 8, count as usize * SYM_SIZE)
        },
        Section::new(".strtab", SHT_STRTAB, 0, 1, string_size),
        Section::new(".shstrtab", SHT_STRTAB, 0, 1, 0),
        Section::new(".note.GNU-stack", SHT_PROGBITS, 0, 1, 0),
    ]);
    let thread = &data.thread;
    if !thread.bytes.is_empty() {
        sections.push(Section::new(
            ".tdata",
            SHT_PROGBITS,
            SHF_ALLOC | SHF_WRITE | SHF_TLS,
            thread.align.max(1) as usize,
            thread.bytes.len(),
        ));
        sections.push(Section::relocations(
            ".rela.tdata",
            TDATA,
            thread.pointers.len(),
        ));
    }
    let debug_info = sections.len() as u16;
    let (debug_abbrev, debug_line) = (debug_info + 1, debug_info + 2);
    if let Some(debug) = &debug {
        let (info, line) = (&debug.info, &debug.line);
        let plain = |name, size| Section::new(name, SHT_PROGBITS, 0, 1, size);
        let fixups = |name, target, section: &dwarf::Section| {
            Section::relocations(name, target, section.relocations.len())
        };
        sections.extend([
            plain(".debug_info", info.bytes.len()),
            plain(".debug_abbrev", debug.abbrev.len()),
            plain(".debug_line", line.bytes.len()),
            fixups(".rela.debug_info", debug_info, info),
            fixups(".rela.debug_line", debug_line, line),
        ]);
    }
    sections[SHSTRTAB as usize].size = sections.iter().map(|s| s.name.len() + 1).sum();
    let (header, size) = headers(&mut sections);
    let mut out = prepend(header, code, size);
    out.resize(sections[DATA as usize].offset, 0);
    out.extend_from_slice(&data.bytes);
    drop(data.bytes);
    out.resize(sections[BSS as usize].offset, 0);

    // A call's displacement counts from the end of its four bytes, but a
    // PC-relative relocation counts from their start.
    for &(at, func) in calls {
        relocation(&mut out, at, indices[func.0 as usize], R_X86_64_PLT32, -4);
    }
    let address = |target| match target {
        DataRef::Bytes(at) => (u32::from(DATA), i64::from(at)),
        DataRef::Zero(at) => (u32::from(BSS), i64::from(at)),
        // A use before a later definition still refers to the same symbol.
        DataRef::Symbol(i) | DataRef::Thread(i) => (indices[names.len() + i as usize], 0),
        DataRef::ThreadBytes(_) | DataRef::Label(_) => unreachable!("not a reference"),
        DataRef::Function(id) => (indices[id.0 as usize], 0),
    };
    for &(at, target) in addresses {
        let (symbol, offset) = address(target);
        if let DataRef::Thread(_) = target {
            relocation(&mut out, at, symbol, R_X86_64_GOTTPOFF, -4);
        } else {
            relocation(&mut out, at, symbol, R_X86_64_64, offset);
        }
    }
    let pointers = |out: &mut Vec<u8>, pointers: Vec<(u32, DataRef, i64)>| {
        for (at, target, addend) in pointers {
            let (symbol, offset) = address(target);
            let value = offset
                .checked_add(addend)
                .ok_or_else(|| Error::global("global pointer initializer is out of range"))?;
            relocation(out, at as usize, symbol, R_X86_64_64, value);
        }
        Ok(())
    };
    pointers(&mut out, data.pointers)?;

    debug_assert_eq!(out.len(), sections[SYMTAB as usize].offset);
    out.extend([0; SYM_SIZE]); // STN_UNDEF
    for section in [TEXT, DATA, BSS] {
        symbol(&mut out, 0, STT_SECTION, section, 0, 0);
    }
    if debug.is_some() {
        symbol(&mut out, 0, STT_SECTION, debug_abbrev, 0, 0);
        symbol(&mut out, 0, STT_SECTION, debug_line, 0, 0);
    }
    let exported = order.filter(|&(i, _)| indices[i] != 0);
    let mut name_at = 1;
    for (i, (name, kind, section, value, size)) in exported.clone() {
        let binding = if indices[i] < first_global {
            0
        } else {
            STB_GLOBAL
        };
        symbol(&mut out, name_at, binding | kind, section, value, size);
        name_at += name.len() as u32 + 1;
    }
    debug_assert_eq!(out.len(), sections[STRTAB as usize].offset);
    out.push(0);
    for (_, (name, ..)) in exported {
        out.extend_from_slice(name.as_bytes());
        out.push(0);
    }
    debug_assert_eq!(out.len(), sections[SHSTRTAB as usize].offset);
    for section in &sections {
        out.extend_from_slice(section.name.as_bytes());
        out.push(0);
    }
    if !data.thread.bytes.is_empty() {
        out.resize(sections[TDATA as usize].offset, 0);
        out.extend_from_slice(&data.thread.bytes);
        out.resize(sections[TDATA as usize + 1].offset, 0);
        pointers(&mut out, data.thread.pointers)?;
    }
    if let Some(debug) = debug {
        out.extend(debug.info.bytes);
        out.extend(debug.abbrev);
        out.extend(debug.line.bytes);
        out.resize(out.len().next_multiple_of(8), 0);
        for (at, target, offset) in debug
            .info
            .relocations
            .into_iter()
            .chain(debug.line.relocations)
        {
            let (symbol, kind) = match target {
                dwarf::Target::Code => (u32::from(TEXT), R_X86_64_64),
                dwarf::Target::Abbrev => (FIRST_GLOBAL, R_X86_64_32),
                dwarf::Target::Line => (FIRST_GLOBAL + 1, R_X86_64_32),
            };
            relocation(&mut out, at, symbol, kind, offset as i64);
        }
    }
    Ok(out)
}

/// Puts a header in front of the code and leaves room for a file of `size`
/// bytes. Moving the code within its own memory is cheaper than filling a
/// second buffer, which costs a page fault for every 4 KiB.
pub(crate) fn prepend(header: Vec<u8>, mut code: Vec<u8>, size: usize) -> Vec<u8> {
    code.reserve_exact(size.saturating_sub(code.len()));
    code.splice(0..0, header);
    code
}

pub(crate) fn relocation(out: &mut Vec<u8>, at: usize, symbol: u32, kind: u32, addend: i64) {
    out.extend((at as u64).to_le_bytes());
    out.extend(kind.to_le_bytes()); // low half of r_info
    out.extend(symbol.to_le_bytes());
    out.extend(addend.to_le_bytes());
}

pub(crate) fn symbol(
    out: &mut Vec<u8>,
    name: u32,
    info: u8,
    section: u16,
    value: usize,
    size: usize,
) {
    out.extend(name.to_le_bytes());
    out.extend([info, 0]); // st_info, default visibility
    out.extend(section.to_le_bytes());
    out.extend((value as u64).to_le_bytes());
    out.extend((size as u64).to_le_bytes());
}

#[derive(Default)]
struct Section {
    name: &'static str,
    kind: u32,
    flags: u64,
    offset: usize,
    size: usize,
    link: u16,
    info: u32,
    align: usize,
    entry_size: usize,
}

impl Section {
    fn new(name: &'static str, kind: u32, flags: u64, align: usize, size: usize) -> Self {
        Section {
            name,
            kind,
            flags,
            align,
            size,
            ..Self::default()
        }
    }

    fn relocations(name: &'static str, target: u16, count: usize) -> Self {
        Section {
            link: SYMTAB,
            info: u32::from(target),
            entry_size: RELA_SIZE,
            ..Self::new(name, SHT_RELA, SHF_INFO_LINK, 8, count * RELA_SIZE)
        }
    }
}

/// Place the section headers directly after the ELF header. BSS has an
/// aligned address like data but occupies no bytes in the file.
fn headers(sections: &mut [Section]) -> (Vec<u8>, usize) {
    let mut end = usize::from(EHDR_SIZE) + sections.len() * usize::from(SHDR_SIZE);
    for section in &mut sections[1..] {
        end = end.next_multiple_of(section.align);
        section.offset = end;
        if section.kind != SHT_NOBITS {
            end += section.size;
        }
    }
    let mut out = Vec::new();
    out.extend(b"\x7FELF");
    out.extend([2, 1, 1, 0]); // 64-bit, little-endian, ELF version 1, System V ABI
    out.extend([0; 8]);
    out.extend(ET_REL.to_le_bytes());
    out.extend(EM_X86_64.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend(0u64.to_le_bytes()); // no entry point
    out.extend(0u64.to_le_bytes()); // no program headers
    out.extend(u64::from(EHDR_SIZE).to_le_bytes()); // e_shoff
    out.extend(0u32.to_le_bytes());
    out.extend(EHDR_SIZE.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(SHDR_SIZE.to_le_bytes());
    out.extend((sections.len() as u16).to_le_bytes());
    out.extend(SHSTRTAB.to_le_bytes());

    let mut name = 0u32;
    for section in sections.iter() {
        out.extend(name.to_le_bytes());
        out.extend(section.kind.to_le_bytes());
        out.extend(section.flags.to_le_bytes());
        out.extend(0u64.to_le_bytes()); // sh_addr
        out.extend((section.offset as u64).to_le_bytes());
        out.extend((section.size as u64).to_le_bytes());
        out.extend(u32::from(section.link).to_le_bytes());
        out.extend(section.info.to_le_bytes());
        out.extend((section.align as u64).to_le_bytes());
        out.extend((section.entry_size as u64).to_le_bytes());
        name += section.name.len() as u32 + 1;
    }
    debug_assert_eq!(out.len(), sections[TEXT as usize].offset);
    (out, end)
}
