//! Read only the ELF64 tables needed for linking. All offsets are relative
//! to the input file until an allocated section is placed in the image.

use super::{Address, Definition, Fixup, Linker, ObjectName, Relocation, Target};
use std::collections::HashMap;

const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;
const SHT_REL: u32 = 9;
const SHT_DYNSYM: u32 = 11;
const SHT_GNU_VERSYM: u32 = 0x6fff_ffff;
const SHF_WRITE: u64 = 1;
const SHF_ALLOC: u64 = 2;
const SHF_GROUP: u64 = 0x200;
const SHF_TLS: u64 = 0x400;
const SHF_COMPRESSED: u64 = 0x800;
const SHF_EXECINSTR: u64 = 4;

// Callers take fields only from complete fixed-size records.
fn half(record: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(record[at..at + 2].try_into().unwrap())
}
fn word(record: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(record[at..at + 4].try_into().unwrap())
}
fn long(record: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(record[at..at + 8].try_into().unwrap())
}
fn slice(bytes: &[u8], at: u64, size: u64) -> Result<&[u8], String> {
    bytes
        .get(at as usize..)
        .and_then(|b| b.get(..size as usize))
        .ok_or_else(|| "truncated ELF file".into())
}
fn name(strings: &[u8], offset: u32) -> Result<&str, String> {
    let tail = strings
        .get(offset as usize..)
        .ok_or("invalid ELF string offset")?;
    let end = tail
        .iter()
        .position(|&b| b == 0)
        .ok_or("unterminated ELF string")?;
    std::str::from_utf8(&tail[..end]).map_err(|_| "invalid symbol name".into())
}

struct Elf<'a> {
    bytes: &'a [u8],
    sections: Vec<&'a [u8]>,
}

impl<'a> Elf<'a> {
    fn parse(bytes: &'a [u8], kind: u16) -> Result<Self, String> {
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
        let headers = slice(bytes, long(bytes, 40), u64::from(half(bytes, 60)) * 64)?;
        Ok(Self {
            bytes,
            sections: headers.chunks_exact(64).collect(),
        })
    }

    fn contents(&self, section: &[u8]) -> Result<&'a [u8], String> {
        slice(self.bytes, long(section, 24), long(section, 32))
    }

    fn table(&self, section: &[u8], size: u64) -> Result<&'a [u8], String> {
        if long(section, 56) != size || long(section, 32) % size != 0 {
            return Err("invalid ELF table entry size".into());
        }
        self.contents(section)
    }

    fn strings(&self, index: u32) -> Result<&'a [u8], String> {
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
                continue;
            }
            let align = (long(section, 48) as usize).max(1);
            let size = long(section, 32) as usize;
            if !align.is_power_of_two()
                || align > 4096
                || flags & (SHF_GROUP | SHF_TLS | SHF_COMPRESSED) != 0
                || matches!(label, ".init" | ".fini" | ".ctors" | ".dtors")
            {
                return Err(format!("unsupported section '{label}'"));
            }
            let base = match kind {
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
                if binding != 1 || kind > 2 || symbol.is_empty() {
                    return Err(format!("unsupported symbol '{symbol}'"));
                }
                if let Some(address) = address {
                    self.undefined.remove(symbol);
                    if let Some(previous) = self.definitions.insert(
                        symbol,
                        Definition {
                            address,
                            kind,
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
                    other => return Err(format!("unsupported x86-64 relocation {other}")),
                };
                let width = if kind == Relocation::Absolute64 { 8 } else { 4 };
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
        Ok(())
    }
}

pub(super) struct Version {
    pub library: &'static str,
    pub name: String,
    pub hash: u32,
}

pub(super) struct Export {
    pub object: Option<usize>,
    pub version: u16,
}

pub(super) struct Object {
    pub size: usize,
    pub names: Vec<String>,
    pub slot: Option<usize>,
}

/// An unversioned lookup can bind to a compatibility implementation.
/// Translate each library's version indices to executable-wide indices.
pub(super) fn exports(
    bytes: &[u8],
    library: &'static str,
    versions: &mut Vec<Version>,
    objects: &mut Vec<Object>,
    out: &mut HashMap<String, Export>,
) -> Result<(), String> {
    const SHT_GNU_VERDEF: u32 = 0x6fff_fffd;
    let elf = Elf::parse(bytes, 3)?;
    let mut indices = HashMap::new();
    if let Some(section) = elf.sections.iter().find(|s| word(s, 4) == SHT_GNU_VERDEF) {
        let strings = elf.strings(word(section, 40))?;
        let mut records = elf.contents(section)?;
        loop {
            let def = slice(records, 0, 20)?;
            let index = half(def, 4);
            let aux = slice(records, u64::from(word(def, 12)), 8)?;
            let version = name(strings, word(aux, 0))?;
            if index > 1 && version != "GLIBC_PRIVATE" {
                // 0 and 1 designate local and unversioned symbols.
                if versions.len() >= 0x7ffe {
                    return Err("too many symbol versions".into());
                }
                indices.insert(index, versions.len() as u16 + 2);
                versions.push(Version {
                    library,
                    name: version.to_owned(),
                    hash: word(def, 8),
                });
            }
            let next = word(def, 16);
            if next == 0 {
                break;
            }
            records = records
                .get(next as usize..)
                .ok_or("invalid version definition")?;
        }
    }
    let table = elf
        .sections
        .iter()
        .find(|s| word(s, 4) == SHT_DYNSYM)
        .ok_or("missing dynamic symbols")?;
    let strings = elf.strings(word(table, 40))?;
    let versions = elf
        .sections
        .iter()
        .find(|s| word(s, 4) == SHT_GNU_VERSYM)
        .map(|s| elf.contents(s))
        .transpose()?;
    // Addresses identify aliases only within one shared library.
    let mut locations = HashMap::new();
    for (i, sym) in elf.table(table, 24)?.chunks_exact(24).enumerate() {
        if half(sym, 6) == 0 || !matches!(sym[4] >> 4, 1 | 2) || sym[5] & 3 != 0 {
            continue;
        }
        let version = if let Some(v) = versions {
            match half(slice(v, (i * 2) as u64, 2)?, 0) {
                1 => 1,
                index => {
                    // Hidden versions have the high bit set and won't match.
                    let Some(&v) = indices.get(&index) else {
                        continue;
                    };
                    v
                }
            }
        } else {
            1
        };
        let symbol = name(strings, word(sym, 0))?;
        let std::collections::hash_map::Entry::Vacant(entry) = out.entry(symbol.to_owned()) else {
            continue;
        };
        let object = match sym[4] & 15 {
            1 => {
                let size = long(sym, 16) as usize;
                let location = (half(sym, 6), long(sym, 8));
                let index = *locations.entry(location).or_insert_with(|| {
                    objects.push(Object {
                        size,
                        names: Vec::new(),
                        slot: None,
                    });
                    objects.len() - 1
                });
                let object = &mut objects[index];
                // A single copy can only represent aliases of the same size.
                if object.size != size {
                    object.size = 0;
                }
                object.names.push(symbol.to_owned());
                Some(index)
            }
            2 | 10 => None,
            _ => continue,
        };
        entry.insert(Export { object, version });
    }
    Ok(())
}
