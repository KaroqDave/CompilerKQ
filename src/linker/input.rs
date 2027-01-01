//! Read only the ELF64 tables needed for linking. All offsets are relative
//! to the input file until an allocated section is placed in the image.

use super::{Address, Definition, Fixup, Linker, ObjectName, Relocation, Target};

pub(super) const SHT_PROGBITS: u32 = 1;
pub(super) const SHT_SYMTAB: u32 = 2;
pub(super) const SHT_STRTAB: u32 = 3;
pub(super) const SHT_RELA: u32 = 4;
pub(super) const SHT_NOBITS: u32 = 8;
const SHT_REL: u32 = 9;
const STT_TLS: u8 = 6;
const STT_GNU_IFUNC: u8 = 10;
pub(super) const SHF_WRITE: u64 = 1;
pub(super) const SHF_ALLOC: u64 = 2;
const SHF_GROUP: u64 = 0x200;
pub(super) const SHF_TLS: u64 = 0x400;
pub(super) const SHF_COMPRESSED: u64 = 0x800;
pub(super) const SHF_EXECINSTR: u64 = 4;

// Callers take fields only from complete fixed-size records.
pub(super) fn half(record: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(record[at..at + 2].try_into().unwrap())
}
pub(super) fn word(record: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(record[at..at + 4].try_into().unwrap())
}
pub(super) fn long(record: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(record[at..at + 8].try_into().unwrap())
}
pub(super) fn slice(bytes: &[u8], at: u64, size: u64) -> Result<&[u8], String> {
    bytes
        .get(at as usize..)
        .and_then(|b| b.get(..size as usize))
        .ok_or_else(|| "truncated ELF file".into())
}
pub(super) fn name(strings: &[u8], offset: u32) -> Result<&str, String> {
    let tail = strings
        .get(offset as usize..)
        .ok_or("invalid ELF string offset")?;
    let end = tail
        .iter()
        .position(|&b| b == 0)
        .ok_or("unterminated ELF string")?;
    std::str::from_utf8(&tail[..end]).map_err(|_| "invalid symbol name".into())
}

pub(super) fn check_header(bytes: &[u8], kind: u16) -> Result<(), String> {
    if bytes.len() < 64
        || !bytes.starts_with(b"\x7fELF\x02\x01\x01")
        || half(bytes, 16) != kind
        || half(bytes, 18) != 62
        || word(bytes, 20) != 1
        || half(bytes, 52) != 64
        || half(bytes, 58) != 64
        || half(bytes, 60) == 0
    {
        return Err("expected an x86-64 ELF file of the correct type".into());
    }
    Ok(())
}

pub(super) struct Elf<'a> {
    bytes: &'a [u8],
    pub sections: Vec<&'a [u8]>,
}

impl<'a> Elf<'a> {
    pub fn parse(bytes: &'a [u8], kind: u16) -> Result<Self, String> {
        check_header(bytes, kind)?;
        let headers = slice(bytes, long(bytes, 40), u64::from(half(bytes, 60)) * 64)?;
        Ok(Self {
            bytes,
            sections: headers.chunks_exact(64).collect(),
        })
    }

    pub fn contents(&self, section: &[u8]) -> Result<&'a [u8], String> {
        slice(self.bytes, long(section, 24), long(section, 32))
    }

    pub fn table(&self, section: &[u8], size: u64) -> Result<&'a [u8], String> {
        if long(section, 56) != size || long(section, 32) % size != 0 {
            return Err("invalid ELF table entry size".into());
        }
        self.contents(section)
    }

    pub fn strings(&self, index: u32) -> Result<&'a [u8], String> {
        let section = self
            .sections
            .get(index as usize)
            .ok_or("invalid string table index")?;
        if word(section, 4) != SHT_STRTAB {
            return Err("expected an ELF string table".into());
        }
        self.contents(section)
    }
}

/// Without an archive index, only the global definitions are needed to
/// decide which members to load. Check section support at extraction time.
pub(super) fn definitions(bytes: &[u8]) -> Result<Vec<&str>, String> {
    let elf = Elf::parse(bytes, 1)?;
    let mut tables = elf.sections.iter().filter(|s| word(s, 4) == SHT_SYMTAB);
    let Some(section) = tables.next() else {
        return Ok(Vec::new());
    };
    if tables.next().is_some() {
        return Err("multiple symbol tables".into());
    }
    let strings = elf.strings(word(section, 40))?;
    let mut names = Vec::new();
    for sym in elf.table(section, 24)?.chunks_exact(24) {
        if sym[4] >> 4 != 0 && half(sym, 6) != 0 {
            names.push(name(strings, word(sym, 0))?);
        }
    }
    Ok(names)
}

impl<'a> Linker<'a> {
    pub(super) fn add(&mut self, file: ObjectName<'a>, bytes: &'a [u8]) -> Result<(), String> {
        let elf = Elf::parse(bytes, 1)?;
        let mut bases = vec![None; elf.sections.len()];
        let mut symtab = None;
        let mut debug = false;
        let section_names = elf.strings(u32::from(half(bytes, 62)))?;
        for (i, &section) in elf.sections.iter().enumerate() {
            let kind = word(section, 4);
            let flags = long(section, 8);
            if kind == SHT_SYMTAB && symtab.replace(i).is_some() {
                return Err("multiple symbol tables".into());
            }
            let label = name(section_names, word(section, 0))?;
            if label == ".note.GNU-stack" && flags & SHF_EXECINSTR != 0 {
                return Err("objects requiring an executable stack are unsupported".into());
            }
            if label.starts_with(".gnu.lto_") {
                return Err("link-time optimization objects are unsupported".into());
            }
            if flags & SHF_ALLOC == 0 {
                debug |= label.starts_with(".debug_");
                continue;
            }
            let align = (long(section, 48) as usize).max(1);
            let size = long(section, 32) as usize;
            if !align.is_power_of_two()
                || align > 4096
                || flags & (SHF_GROUP | SHF_COMPRESSED) != 0
                || matches!(label, ".init" | ".fini" | ".ctors" | ".dtors")
            {
                return Err(format!("unsupported section '{label}'"));
            }
            let base = match kind {
                // Keep zeros in the image as well. It is usually tiny.
                SHT_NOBITS | SHT_PROGBITS if flags & SHF_TLS != 0 => {
                    let start = self.thread.len().next_multiple_of(align);
                    if size > (64 << 20) - start.min(64 << 20) {
                        return Err("thread-local storage exceeds 64 MiB".into());
                    }
                    self.thread.resize(start, 0);
                    if kind == SHT_PROGBITS {
                        self.thread.extend(elf.contents(section)?);
                    } else {
                        self.thread.resize(start + size, 0);
                    }
                    self.thread_align = self.thread_align.max(align);
                    Address::Thread(start)
                }
                SHT_NOBITS if flags & SHF_EXECINSTR == 0 => {
                    let start = self.bss.next_multiple_of(align);
                    self.bss = start
                        .checked_add(size)
                        .filter(|&n| n <= u32::MAX as usize)
                        .ok_or("zero-initialized data exceeds 4 GiB")?;
                    Address::Bss(start)
                }
                SHT_PROGBITS => {
                    let contents = elf.contents(section)?;
                    let (segment, base) = if flags & SHF_EXECINSTR != 0 {
                        if flags & SHF_WRITE != 0 {
                            return Err("writable executable section".into());
                        }
                        (&mut self.code, Address::Code as fn(usize) -> Address)
                    } else {
                        (&mut self.data, Address::Data as fn(usize) -> Address)
                    };
                    let start = segment.len().next_multiple_of(align);
                    segment.resize(start, 0);
                    segment.extend(contents);
                    if label == ".eh_frame" {
                        let complete = self.unwind.add(contents, start);
                        if !complete.map_err(|e| format!("{e} in section '{label}'"))? {
                            self.unwind
                                .incomplete
                                .get_or_insert_with(|| file.to_string());
                        }
                    }
                    base(start)
                }
                // GNU property notes do not contain executable bytes.
                7 if label == ".note.gnu.property" => continue,
                _ => return Err(format!("unsupported allocated section '{label}'")),
            };
            bases[i] = Some(base);
        }
        let symtab = symtab.ok_or("missing symbol table")?;
        let section = elf.sections[symtab];
        let strings = elf.strings(word(section, 40))?;
        let mut symbols = Vec::new();
        for sym in elf.table(section, 24)?.chunks_exact(24) {
            let index = half(sym, 6) as usize;
            let value = long(sym, 8) as usize;
            let binding = sym[4] >> 4;
            let kind = sym[4] & 15;
            let symbol = name(strings, word(sym, 0))?;
            // The address is that of a function that picks the implementation
            // when the program starts. Nothing would call it.
            if kind == STT_GNU_IFUNC {
                return Err(format!("unsupported indirect function '{symbol}'"));
            }
            let address = match index {
                0 => None,
                0xfff1 => Some(Address::Absolute(value)),
                _ => {
                    let base = bases.get(index).ok_or("invalid symbol section index")?;
                    let size = long(elf.sections[index], 32);
                    if kind == 2
                        && (!matches!(base, Some(Address::Code(_))) || value as u64 >= size)
                    {
                        return Err(format!("function '{symbol}' outside code"));
                    }
                    if value as u64 > size || long(sym, 16) > size - value as u64 {
                        return Err(format!("symbol '{symbol}' outside section"));
                    }
                    base.map(|b| b.offset(value))
                }
            };
            let target = if binding == 0 {
                address.map(Target::Local)
            } else {
                if binding != 1 || !matches!(kind, 0..=2 | STT_TLS) || symbol.is_empty() {
                    return Err(format!("unsupported symbol '{symbol}'"));
                }
                if let Some(address) = address {
                    self.undefined.remove(symbol);
                    if self.multiple_definitions && self.definitions.contains_key(symbol) {
                        symbols.push(Some(Target::Named(symbol, kind)));
                        continue;
                    }
                    if let Some(previous) = self.definitions.insert(
                        symbol,
                        Definition {
                            address,
                            kind,
                            size: long(sym, 16),
                            visible: matches!(sym[5] & 3, 0 | 3),
                            file,
                        },
                    ) {
                        return Err(format!(
                            "multiple definition of '{symbol}' (also in {})",
                            previous.file
                        ));
                    }
                } else if index != 0 || sym[5] & 3 != 0 {
                    return Err(format!("unsupported symbol '{symbol}'"));
                } else if !self.definitions.contains_key(symbol) {
                    self.undefined.insert(symbol);
                }
                Some(Target::Named(symbol, kind))
            };
            symbols.push(target);
        }

        for &section in &elf.sections {
            if !matches!(word(section, 4), SHT_REL | SHT_RELA) {
                continue;
            }
            let index = word(section, 44) as usize;
            let Some(base) = *bases.get(index).ok_or("invalid relocation section index")? else {
                continue;
            };
            if word(section, 4) != SHT_RELA
                || word(section, 40) as usize != symtab
                || matches!(base, Address::Bss(_))
            {
                return Err("unsupported relocation table".into());
            }
            let size = long(elf.sections[index], 32);
            for rela in elf.table(section, 24)?.chunks_exact(24) {
                let kind = match word(rela, 8) {
                    0 => continue,
                    1 => Relocation::Absolute64,
                    2 => Relocation::Pc32,
                    4 => Relocation::Plt32,
                    9 | 41 | 42 => Relocation::GotPcRel,
                    10 => Relocation::Unsigned32,
                    11 => Relocation::Signed32,
                    18 => Relocation::Thread64,
                    22 => Relocation::ThreadSlot,
                    23 => Relocation::Thread32,
                    other => return Err(format!("unsupported x86-64 relocation {other}")),
                };
                let width = match kind {
                    Relocation::Absolute64 | Relocation::Thread64 => 8,
                    _ => 4,
                };
                let at = long(rela, 0);
                if at > size || size - at < width {
                    return Err("relocation outside section".into());
                }
                let target = symbols
                    .get(word(rela, 12) as usize)
                    .copied()
                    .flatten()
                    .ok_or("invalid relocation symbol")?;
                self.fixups.push(Fixup {
                    at: base.offset(at as usize),
                    target,
                    kind,
                    addend: long(rela, 16) as i64,
                });
            }
        }
        if debug {
            self.debug
                .add(file, &elf, section_names, symtab, &symbols)?;
        }
        Ok(())
    }
}
