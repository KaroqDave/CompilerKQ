//! Combine objects into one for a later link. Each input section stays a
//! section of its own, so no contents move and relocations keep their
//! offsets and addends. Only symbols with external linkage are merged.

use super::input::{Elf, SHT_STRTAB, half, long, name, word};
use crate::hash::HashMap;

const SHT_SYMTAB: u32 = 2;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;
const SHT_REL: u32 = 9;
const SHF_INFO_LINK: u64 = 0x40;
const SHF_GROUP: u64 = 0x200;
const HEADER: usize = 64;
const SYMBOL: usize = 24;
const COMMON: u16 = 0xfff2;

struct Section<'a> {
    name: &'a str,
    header: [u8; HEADER],
    contents: Vec<u8>,
}

// A symbol's fields without the name, for the output's section table.
type Symbol<'a> = (&'a str, [u8; SYMBOL]);

#[derive(Default)]
struct Combined<'a> {
    sections: Vec<Section<'a>>,
    locals: Vec<Symbol<'a>>,
    globals: Vec<(Symbol<'a>, &'a str)>,
    names: HashMap<&'a str, usize>,
    // Output relocation sections and their symbols' places.
    relocations: Vec<(usize, Vec<Place>)>,
}

#[derive(Clone, Copy)]
enum Place {
    Local(usize),
    Global(usize),
}

fn put(record: &mut [u8], at: usize, bytes: &[u8]) {
    record[at..at + bytes.len()].copy_from_slice(bytes);
}

pub fn combine(inputs: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let mut out = Combined::default();
    for &(path, bytes) in inputs {
        out.add(path, bytes).map_err(|e| format!("{path}: {e}"))?;
    }
    out.write()
}

impl<'a> Combined<'a> {
    fn add(&mut self, path: &'a str, bytes: &'a [u8]) -> Result<(), String> {
        let elf = Elf::parse(bytes, 1)?;
        let names = u32::from(half(bytes, 62));
        let section_names = elf.strings(names)?;
        let mut tables =
            (1..elf.sections.len()).filter(|&i| word(elf.sections[i], 4) == SHT_SYMTAB);
        let symtab = tables.next().ok_or("missing symbol table")?;
        if tables.next().is_some() {
            return Err("multiple symbol tables".into());
        }
        let strtab = word(elf.sections[symtab], 40);
        // The output's tables replace those of each input.
        let mut indices = vec![0u16; elf.sections.len()];
        let mut kept = Vec::new();
        for (i, &section) in elf.sections.iter().enumerate().skip(1) {
            let kind = word(section, 4);
            if i == symtab || kind == SHT_STRTAB && [names, strtab].contains(&(i as u32)) {
                continue;
            }
            let label = name(section_names, word(section, 0))?;
            // Section groups and extended section indices.
            if long(section, 8) & SHF_GROUP != 0 || matches!(kind, 17 | 18) {
                return Err(format!("unsupported section '{label}' with '-r'"));
            }
            if label.starts_with(".gnu.lto_") {
                return Err("link-time optimization objects are unsupported".into());
            }
            self.sections.push(Section {
                name: label,
                header: section.try_into().unwrap(),
                contents: match kind {
                    SHT_NOBITS => Vec::new(),
                    _ => elf.contents(section)?.to_vec(),
                },
            });
            if self.sections.len() >= 0xfef0 {
                return Err("too many sections".into());
            }
            indices[i] = self.sections.len() as u16;
            kept.push(i);
        }
        let places = self.symbols(path, &elf, symtab, strtab, &indices)?;
        let index = |old: u32| {
            indices
                .get(old as usize)
                .filter(|&&new| new != 0)
                .map(|&new| u32::from(new))
                .ok_or("invalid section reference")
        };
        for i in kept {
            let old = elf.sections[i];
            let (kind, link, info) = (word(old, 4), word(old, 40), word(old, 44));
            let at = usize::from(indices[i]) - 1;
            let header = &mut self.sections[at].header;
            if matches!(kind, SHT_RELA | SHT_REL) {
                elf.table(old, if kind == SHT_RELA { 24 } else { 16 })?;
                if link as usize != symtab {
                    return Err("unsupported relocation table".into());
                }
                put(header, 44, &index(info)?.to_le_bytes());
                self.relocations.push((at, places.clone()));
                continue;
            }
            if link != 0 {
                put(header, 40, &index(link)?.to_le_bytes());
            }
            if long(old, 8) & SHF_INFO_LINK != 0 {
                put(header, 44, &index(info)?.to_le_bytes());
            }
        }
        Ok(())
    }

    fn symbols(
        &mut self,
        path: &'a str,
        elf: &Elf<'a>,
        symtab: usize,
        strtab: u32,
        indices: &[u16],
    ) -> Result<Vec<Place>, String> {
        let strings = elf.strings(strtab)?;
        let mut places = Vec::new();
        for old in elf
            .table(elf.sections[symtab], SYMBOL as u64)?
            .chunks_exact(SYMBOL)
        {
            let label = name(strings, word(old, 0))?;
            let mut symbol: [u8; SYMBOL] = old.try_into().unwrap();
            let section = half(old, 6);
            if section == COMMON {
                return Err(format!("unsupported common symbol '{label}'"));
            }
            if section != 0 && section < 0xff00 {
                let new = indices.get(usize::from(section)).filter(|&&new| new != 0);
                let new = new.ok_or("invalid symbol section index")?;
                put(&mut symbol, 6, &new.to_le_bytes());
            }
            let binding = old[4] >> 4;
            if binding == 0 {
                places.push(Place::Local(self.locals.len()));
                // The output starts with its own empty symbol.
                self.locals.push((label, symbol));
                continue;
            }
            if binding > 2 || label.is_empty() {
                return Err(format!("unsupported symbol '{label}'"));
            }
            let at = *self.names.entry(label).or_insert(self.globals.len());
            places.push(Place::Global(at));
            let Some(((_, known), file)) = self.globals.get_mut(at) else {
                self.globals.push(((label, symbol), path));
                continue;
            };
            let (weak, known_weak) = (binding == 2, known[4] >> 4 == 2);
            let (defined, known_defined) = (section != 0, half(known, 6) != 0);
            if defined && known_defined && !weak && !known_weak {
                return Err(format!("multiple definition of '{label}' (also in {file})"));
            }
            // Of the nonzero values, the smallest is the most restrictive.
            let visibility = match (symbol[5] & 3, known[5] & 3) {
                (a, 0) | (0, a) => a,
                (a, b) => a.min(b),
            };
            if (defined, !weak) > (known_defined, !known_weak) {
                *known = symbol;
                *file = path;
            }
            known[5] = known[5] & !3 | visibility;
        }
        Ok(places)
    }

    fn write(mut self) -> Result<Vec<u8>, String> {
        let locals = self.locals.len() + 1;
        let symtab = self.sections.len() as u32 + 1;
        for (at, places) in &self.relocations {
            let section = &mut self.sections[*at];
            put(&mut section.header, 40, &symtab.to_le_bytes());
            let size = long(&section.header, 56) as usize;
            for record in section.contents.chunks_exact_mut(size) {
                let symbol = match places.get(word(record, 12) as usize) {
                    Some(Place::Local(i)) => i + 1,
                    Some(Place::Global(i)) => i + locals,
                    None => return Err("invalid relocation symbol".into()),
                };
                put(record, 12, &(symbol as u32).to_le_bytes());
            }
        }
        let mut table =
            |name, kind: u32, link: u32, info: u32, align: u64, entry: u64, contents| {
                let mut header = [0; HEADER];
                put(&mut header, 4, &kind.to_le_bytes());
                put(&mut header, 40, &link.to_le_bytes());
                put(&mut header, 44, &info.to_le_bytes());
                put(&mut header, 48, &align.to_le_bytes());
                put(&mut header, 56, &entry.to_le_bytes());
                self.sections.push(Section {
                    name,
                    header,
                    contents,
                });
            };
        let mut strings = vec![0];
        let mut symbols = vec![0; SYMBOL];
        let globals = self.globals.iter().map(|(symbol, _)| symbol);
        for (name, symbol) in self.locals.iter().chain(globals) {
            let at = if name.is_empty() {
                0
            } else {
                let at = strings.len() as u32;
                strings.extend(name.as_bytes());
                strings.push(0);
                at
            };
            symbols.extend(at.to_le_bytes());
            symbols.extend(&symbol[4..]);
        }
        let entry = SYMBOL as u64;
        table(
            ".symtab",
            SHT_SYMTAB,
            symtab + 1,
            locals as u32,
            8,
            entry,
            symbols,
        );
        table(".strtab", SHT_STRTAB, 0, 0, 1, 0, strings);
        table(".shstrtab", SHT_STRTAB, 0, 0, 1, 0, Vec::new());
        let mut names = vec![0];
        for section in &mut self.sections {
            put(&mut section.header, 0, &(names.len() as u32).to_le_bytes());
            names.extend(section.name.as_bytes());
            names.push(0);
        }
        self.sections.last_mut().unwrap().contents = names;

        let count = self.sections.len() + 1;
        let mut out = vec![0; HEADER + count * HEADER];
        put(&mut out, 0, b"\x7fELF\x02\x01\x01");
        put(&mut out, 16, &[1, 0, 62, 0, 1]); // relocatable, x86-64, ELF version 1
        put(&mut out, 40, &(HEADER as u64).to_le_bytes()); // e_shoff
        put(&mut out, 52, &(HEADER as u16).to_le_bytes());
        put(&mut out, 58, &(HEADER as u16).to_le_bytes());
        put(&mut out, 60, &(count as u16).to_le_bytes());
        put(&mut out, 62, &(count as u16 - 1).to_le_bytes());
        for (i, section) in self.sections.iter().enumerate() {
            let align = long(&section.header, 48).max(1);
            if !align.is_power_of_two() || align > 1 << 20 {
                return Err(format!("unsupported alignment of '{}'", section.name));
            }
            out.resize(out.len().next_multiple_of(align as usize), 0);
            let at = HEADER + (i + 1) * HEADER;
            let start = out.len() as u64;
            put(&mut out, at, &section.header);
            put(&mut out, at + 24, &start.to_le_bytes());
            if word(&section.header, 4) != SHT_NOBITS {
                let size = section.contents.len() as u64;
                put(&mut out, at + 32, &size.to_le_bytes());
            }
            out.extend(&section.contents);
        }
        Ok(out)
    }
}
