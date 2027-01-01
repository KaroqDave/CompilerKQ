//! Concatenate the debug sections of all inputs and describe the finished
//! executable with section headers, which tools such as strip need, and
//! symbols for debuggers. Nothing here is mapped when the program runs.

use super::input::{
    Elf, SHF_ALLOC, SHF_COMPRESSED, SHF_EXECINSTR, SHF_TLS, SHF_WRITE, SHT_NOBITS, SHT_PROGBITS,
    SHT_RELA, SHT_STRTAB, SHT_SYMTAB, half, long, name, word,
};
use super::{Address, Definition, ObjectName, Target, dynamic::Tables};
use crate::hash::HashMap;
use crate::{elf, object};
use std::ops::Range;

const SHT_DYNAMIC: u32 = 6;

#[derive(Default)]
pub(super) struct Debug<'a> {
    sections: Vec<(&'a str, Vec<u8>)>,
    fixups: Vec<Fixup<'a>>,
    symbols: Vec<Symbol<'a>>,
}

struct Symbol<'a> {
    name: &'a str,
    address: Address,
    kind: u8,
    size: usize,
}

struct Fixup<'a> {
    section: usize,
    at: usize,
    wide: bool,
    target: Value<'a>,
    addend: i64,
}

enum Value<'a> {
    /// An offset from the start of an output debug section.
    Offset(u64),
    Symbol(Target<'a>),
}

/// Where the parts of the image ended up.
pub(super) struct Layout {
    /// Everything the linker adds follows the code of the objects: one
    /// stub for each imported function, and then the startup code.
    pub code: usize,
    pub stubs: Range<usize>,
    pub data: u64,
    pub data_len: usize,
    /// The image for thread-local storage, which is part of the data.
    pub thread: Range<usize>,
    pub thread_align: usize,
    pub bss: u64,
    pub bss_len: usize,
    pub tables: Option<Tables>,
    /// The place of the interpreter's name in the file.
    pub interpreter: usize,
}

impl<'a> Debug<'a> {
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    pub fn add(
        &mut self,
        file: ObjectName<'a>,
        elf: &Elf<'a>,
        names: &'a [u8],
        symtab: usize,
        symbols: &[Option<Target<'a>>],
    ) -> Result<(), String> {
        // The output section and the offset there of each input section.
        let mut bases = vec![None; elf.sections.len()];
        let mut inputs = Vec::new();
        for (i, &section) in elf.sections.iter().enumerate() {
            let label = name(names, word(section, 0))?;
            if word(section, 4) != SHT_PROGBITS
                || long(section, 8) & SHF_ALLOC != 0
                || !label.starts_with(".debug_")
            {
                continue;
            }
            // The sections refer to each other, so keep all or none.
            if long(section, 8) & SHF_COMPRESSED != 0 {
                eprintln!(
                    "kqcc: warning: {file}: compressed debugging information is not supported"
                );
                return Ok(());
            }
            inputs.push((i, label, section));
        }
        for (i, label, section) in inputs {
            let align = (long(section, 48) as usize).max(1);
            if !align.is_power_of_two() || align > 4096 {
                return Err(format!("unsupported section '{label}'"));
            }
            let out = match self.sections.iter().position(|s| s.0 == label) {
                Some(out) => out,
                None => {
                    self.sections.push((label, Vec::new()));
                    self.sections.len() - 1
                }
            };
            let bytes = &mut self.sections[out].1;
            bytes.resize(bytes.len().next_multiple_of(align), 0);
            bases[i] = Some((out, bytes.len()));
            bytes.extend(elf.contents(section)?);
        }
        let table = elf.table(elf.sections[symtab], 24)?;
        for &section in &elf.sections {
            if word(section, 4) != SHT_RELA {
                continue;
            }
            let index = word(section, 44) as usize;
            let Some(&Some((out, base))) = bases.get(index) else {
                continue;
            };
            if word(section, 40) as usize != symtab {
                return Err("unsupported relocation table".into());
            }
            let size = long(elf.sections[index], 32);
            for rela in elf.table(section, 24)?.chunks_exact(24) {
                let wide = match word(rela, 8) {
                    0 => continue,
                    1 | 17 => true,
                    10 | 21 => false, // the last two are thread-local
                    other => return Err(format!("unsupported debug relocation {other}")),
                };
                let at = long(rela, 0);
                if at > size || size - at < if wide { 8 } else { 4 } {
                    return Err("relocation outside section".into());
                }
                let index = word(rela, 12) as usize;
                let target = match symbols.get(index).ok_or("invalid relocation symbol")? {
                    Some(target) => Value::Symbol(*target),
                    None => {
                        // Code and data have addresses. What is left are
                        // the debug sections, which only have offsets.
                        let symbol = &table[index * 24..][..24];
                        match bases.get(half(symbol, 6) as usize) {
                            Some(Some((_, base))) => {
                                Value::Offset((*base as u64).wrapping_add(long(symbol, 8)))
                            }
                            _ => return Err("invalid relocation symbol".into()),
                        }
                    }
                };
                self.fixups.push(Fixup {
                    section: out,
                    at: base + at as usize,
                    wide,
                    target,
                    addend: long(rela, 16) as i64,
                });
            }
        }
        Ok(())
    }

    /// Call before adding imports, which the libraries define.
    pub fn symbols(&mut self, definitions: &HashMap<&'a str, Definition<'a>>) {
        self.symbols
            .extend(definitions.iter().map(|(&name, d)| Symbol {
                name,
                address: d.address,
                kind: d.kind,
                size: d.size as usize,
            }));
        self.symbols.sort_unstable_by_key(|s| s.name);
    }

    pub fn write(
        mut self,
        mut out: Vec<u8>,
        layout: &Layout,
        definitions: &HashMap<&str, Definition<'_>>,
        debug: bool,
    ) -> Result<Vec<u8>, String> {
        if !debug {
            headers(&out, layout).0.write(&mut out);
            return Ok(out);
        }
        for fixup in self.fixups {
            let address = match fixup.target {
                Value::Offset(offset) => offset,
                Value::Symbol(Target::Local(address)) => address.value(layout.data, layout.bss),
                // Debugging information alone does not import a symbol. Zero
                // tells the debugger that the object is not in the program.
                Value::Symbol(Target::Named(name, _)) => definitions
                    .get(name)
                    .map_or(0, |d| d.address.value(layout.data, layout.bss)),
            };
            let value = address.wrapping_add_signed(fixup.addend);
            let dst = &mut self.sections[fixup.section].1[fixup.at..];
            if fixup.wide {
                dst[..8].copy_from_slice(&value.to_le_bytes());
            } else {
                let value = u32::try_from(value).map_err(|_| "debug relocation out of range")?;
                dst[..4].copy_from_slice(&value.to_le_bytes());
            }
        }

        let (mut headers, sections) = headers(&out, layout);
        for (name, bytes) in &self.sections {
            let start = out.len();
            out.extend(bytes);
            headers.add(name, SHT_PROGBITS, 0, 0, start..out.len(), 1);
        }

        let mut strings = vec![0];
        let mut symbol = |out: &mut Vec<u8>, name: &str, info, section, value: u64, size| {
            let at = strings.len() as u32;
            object::symbol(out, at, info, section, value as usize, size);
            strings.extend(name.as_bytes());
            strings.push(0);
        };
        out.resize(out.len().next_multiple_of(8), 0);
        let start = out.len();
        object::symbol(&mut out, 0, 0, 0, 0, 0);
        let end = layout.stubs.end;
        let entry = elf::CODE_ADDR + end as u64;
        let (init, size) = (sections.text + 2, layout.code - end);
        symbol(&mut out, "_start", 2, init, entry, size); // a local function
        let thread = &layout.thread;
        for entry in self.symbols {
            let section = match entry.address {
                Address::Code(_) => sections.text,
                Address::Data(n) if n >= thread.end && !thread.is_empty() => sections.data + 2,
                Address::Data(_) => sections.data,
                Address::Thread(_) => sections.data + 1,
                Address::Bss(_) => sections.bss,
                Address::Absolute(_) => 0xfff1,
            };
            let value = entry.address.value(layout.data, layout.bss);
            let info = 1 << 4 | entry.kind;
            symbol(&mut out, entry.name, info, section, value, entry.size);
        }
        headers.add(".symtab", SHT_SYMTAB, 0, 0, start..out.len(), 8);
        let start = out.len();
        out.extend(strings);
        headers.add(".strtab", SHT_STRTAB, 0, 0, start..out.len(), 1);
        headers.write(&mut out);
        Ok(out)
    }
}

/// The indices of the sections that symbols are in.
struct Sections {
    text: u16,
    data: u16,
    bss: u16,
}

/// Describes what the program loads.
fn headers(out: &[u8], layout: &Layout) -> (Headers, Sections) {
    let mut headers = Headers::default();
    headers.add("", 0, 0, 0, 0..0, 1);
    let flags = SHF_ALLOC | SHF_WRITE;
    let bss = out.len()..out.len() + layout.bss_len;
    let Range { start, end } = layout.stubs;
    // Tools that rewrite the file keep only what a section covers.
    if layout.tables.is_some() {
        let file = layout.interpreter..layout.interpreter + elf::INTERPRETER.len();
        let address = elf::BASE_ADDR + file.start as u64;
        headers.add(".interp", SHT_PROGBITS, SHF_ALLOC, address, file, 1);
    }
    let text_section = headers.len();
    let mut code = |name, range: Range<usize>, align| {
        let address = elf::CODE_ADDR + range.start as u64;
        let file = elf::PAGE_SIZE as usize;
        let file = file + range.start..file + range.end;
        let flags = SHF_ALLOC | SHF_EXECINSTR;
        headers.add(name, SHT_PROGBITS, flags, address, file, align);
    };
    code(".text", 0..start, 16);
    // Debuggers step over the stubs when they have this name.
    code(".plt", start..end, 1);
    code(".init", end..layout.code, 1);
    let mut data = |name, kind, flags, range: Range<usize>, align| {
        let address = layout.data + range.start as u64;
        // Without data the file ends before the page where it would be.
        let file = ((layout.data - elf::BASE_ADDR) as usize).min(out.len());
        let file = file + range.start..file + range.end;
        headers.add(name, kind, flags, address, file, align);
    };
    let data_section = text_section + 3;
    // The tables for the loader are at the end of the data.
    let data_end = layout
        .tables
        .as_ref()
        .map_or(layout.data_len, |tables| tables.strings.start);
    let Range {
        start: image,
        end: rest,
    } = layout.thread;
    if layout.thread.is_empty() {
        data(".data", SHT_PROGBITS, flags, 0..data_end, 16);
    } else {
        let align = layout.thread_align as u64;
        data(".data", SHT_PROGBITS, flags, 0..image, 16);
        data(".tdata", SHT_PROGBITS, flags | SHF_TLS, image..rest, align);
        data(".data1", SHT_PROGBITS, flags, rest..data_end, 1);
    }
    if let Some(tables) = &layout.tables {
        data(".dynstr", SHT_STRTAB, flags, tables.strings.clone(), 1);
        data(".dynamic", SHT_DYNAMIC, flags, tables.dynamic.clone(), 8);
    }
    let bss_section = headers.len();
    headers.add(".bss", SHT_NOBITS, flags, layout.bss, bss, 16);
    let sections = Sections {
        text: text_section,
        data: data_section,
        bss: bss_section,
    };
    (headers, sections)
}

#[derive(Default)]
struct Headers {
    bytes: Vec<u8>,
    names: Vec<u8>,
}

impl Headers {
    fn len(&self) -> u16 {
        (self.bytes.len() / 64) as u16
    }

    fn add(
        &mut self,
        name: &str,
        kind: u32,
        flags: u64,
        address: u64,
        file: Range<usize>,
        align: u64,
    ) {
        // The strings follow the symbols, two of which are local, and
        // precede the dynamic table.
        let index = u32::from(self.len());
        let (link, info, entry) = match kind {
            SHT_SYMTAB => (index + 1, 2, 24),
            SHT_DYNAMIC => (index - 1, 0, 16),
            _ => (0, 0, 0u64),
        };
        let out = &mut self.bytes;
        out.extend((self.names.len() as u32).to_le_bytes());
        out.extend(kind.to_le_bytes());
        for field in [flags, address, file.start as u64, file.len() as u64] {
            out.extend(field.to_le_bytes());
        }
        out.extend(link.to_le_bytes());
        out.extend(u32::to_le_bytes(info));
        out.extend(align.to_le_bytes());
        out.extend(entry.to_le_bytes());
        self.names.extend(name.as_bytes());
        self.names.push(0);
    }

    /// Append the headers and refer to them from the ELF header.
    fn write(mut self, out: &mut Vec<u8>) {
        const NAME: &str = ".shstrtab";
        let start = out.len();
        let end = start + self.names.len() + NAME.len() + 1;
        self.add(NAME, SHT_STRTAB, 0, 0, start..end, 1);
        out.extend(&self.names);
        out.resize(out.len().next_multiple_of(8), 0);
        let count = self.len();
        let offset = out.len() as u64;
        out.extend(&self.bytes);
        out[40..48].copy_from_slice(&offset.to_le_bytes()); // e_shoff
        for (at, value) in [(58, 64), (60, count), (62, count - 1)] {
            out[at..at + 2].copy_from_slice(&value.to_le_bytes());
        }
    }
}
