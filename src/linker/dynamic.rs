//! Eager dynamic imports. Only writable slots and copies need loader
//! relocations. All references in executable pages are fixed at link time.

use super::{Address, Definition, Fixup, Linker, Relocation, Target, input};
use crate::{codegen, object};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

#[derive(Default)]
pub(super) struct Imports<'a> {
    libraries: Vec<&'static str>,
    exports: HashMap<String, input::Export>,
    versions: Vec<input::Version>,
    entries: Vec<Import<'a>>,
}

struct Import<'a> {
    name: &'a str,
    slot: usize,
    function: Option<u64>,
    size: usize,
}

impl<'a> Imports<'a> {
    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn library(&mut self, soname: &'static str) -> Result<(), String> {
        let path = [
            "/lib/x86_64-linux-gnu",
            "/usr/lib/x86_64-linux-gnu",
            "/lib64",
            "/usr/lib64",
            "/lib",
            "/usr/lib",
        ]
        .iter()
        .map(|dir| Path::new(dir).join(soname))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("cannot find {soname}"))?;
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        input::exports(&bytes, soname, &mut self.versions, &mut self.exports)?;
        self.libraries.push(soname);
        Ok(())
    }

    pub(super) fn add(
        &mut self,
        linker: &mut Linker<'a>,
        name: &'a str,
        math: bool,
    ) -> Result<(), String> {
        if self.libraries.is_empty() {
            if math {
                self.library("libm.so.6")?;
            }
            self.library("libc.so.6")?;
        }
        let wrapper = name == "atexit";
        let symbol = if wrapper { "__cxa_atexit" } else { name };
        let &input::Export { kind, size, .. } = self
            .exports
            .get(symbol)
            .ok_or_else(|| format!("undefined reference to '{name}'"))?;
        let address = if kind == 2 {
            let slot = linker.slot(8, 8);
            let stub = Address::Code(linker.code.len());
            linker.code.extend(codegen::import_stub(wrapper));
            linker.fixups.push(Fixup {
                at: Address::Code(linker.code.len() - 4),
                target: Target::Local(Address::Data(slot)),
                kind: Relocation::Pc32,
                addend: -4,
            });
            self.entries.push(Import {
                name: symbol,
                slot,
                function: Some(if wrapper { 0 } else { stub.value(0, 0) }),
                size: 0,
            });
            stub
        } else {
            // R_X86_64_COPY gives the executable and the library a single
            // address even for an absolute reference to a variable like stdout.
            if size == 0 {
                return Err(format!("unknown size of imported object '{name}'"));
            }
            let slot = linker.slot(size, 64);
            self.entries.push(Import {
                name: symbol,
                slot,
                function: None,
                size,
            });
            Address::Data(slot)
        };
        linker.definitions.insert(
            name,
            Definition {
                address,
                kind,
                file: "shared library",
            },
        );
        Ok(())
    }

    pub(super) fn write(self, data: &mut Vec<u8>, base: u64) -> Option<Range<usize>> {
        if self.is_empty() {
            return None;
        }
        let mut strings = vec![0u8];
        let mut string = |s: &str| {
            let at = strings.len();
            strings.extend(s.as_bytes());
            strings.push(0);
            at
        };
        let mut tags = Vec::<(u64, u64)>::new();
        for lib in &self.libraries {
            tags.push((1, string(lib) as u64)); // DT_NEEDED
        }

        data.resize(data.len().next_multiple_of(8), 0);
        let symtab = base + data.len() as u64;
        data.extend([0; 24]);
        for entry in &self.entries {
            // A nonzero value on an undefined function makes its PLT entry
            // the canonical address for function pointers across libraries.
            let (info, section, value) = match entry.function {
                Some(stub) => (0x12, 0, stub),
                None => (0x11, 1, base + entry.slot as u64),
            };
            object::symbol(
                data,
                string(entry.name) as u32,
                info,
                section,
                value as usize,
                entry.size,
            );
        }
        let rela = base + data.len() as u64;
        for (i, entry) in self.entries.iter().enumerate() {
            let kind = if entry.function.is_some() { 7 } else { 5 }; // JUMP_SLOT or COPY
            object::relocation(data, base as usize + entry.slot, i as u32 + 1, kind, 0);
        }
        let hash = base + data.len() as u64;
        // A single SysV hash bucket, chaining the small set of imports.
        let n = self.entries.len() as u32;
        for word in [1, n + 1, 1, 0].into_iter().chain(2..=n).chain([0]) {
            data.extend(word.to_le_bytes());
        }
        let indices: Vec<_> = self
            .entries
            .iter()
            .map(|e| self.exports[e.name].version)
            .collect();
        if indices.iter().any(|&v| v > 1) {
            tags.push((0x6fff_fff0, base + data.len() as u64)); // DT_VERSYM
            data.extend(0u16.to_le_bytes());
            for index in &indices {
                data.extend(index.to_le_bytes());
            }
            data.resize(data.len().next_multiple_of(8), 0);
            tags.push((0x6fff_fffe, base + data.len() as u64)); // DT_VERNEED
            let mut count = 0;
            let mut last = 0;
            for library in self.libraries {
                let needed: Vec<_> = self
                    .versions
                    .iter()
                    .enumerate()
                    .filter(|(i, v)| v.library == library && indices.contains(&(*i as u16 + 2)))
                    .collect();
                if needed.is_empty() {
                    continue;
                }
                count += 1;
                // Each Elf64_Verneed is followed by its Elf64_Vernaux records.
                last = data.len();
                data.extend(1u16.to_le_bytes());
                data.extend((needed.len() as u16).to_le_bytes());
                data.extend((string(library) as u32).to_le_bytes());
                data.extend(16u32.to_le_bytes());
                data.extend((16 * (needed.len() as u32 + 1)).to_le_bytes());
                for (i, v) in needed {
                    data.extend(v.hash.to_le_bytes());
                    data.extend(0u16.to_le_bytes());
                    data.extend((i as u16 + 2).to_le_bytes());
                    data.extend((string(&v.name) as u32).to_le_bytes());
                    data.extend(16u32.to_le_bytes());
                }
                let end = data.len();
                data[end - 4..].fill(0);
            }
            data[last + 12..last + 16].fill(0);
            tags.push((0x6fff_ffff, count)); // DT_VERNEEDNUM
        }
        let strtab = base + data.len() as u64;
        data.extend(&strings);
        data.resize(data.len().next_multiple_of(8), 0);
        let start = data.len();
        tags.extend([
            (4, hash),
            (5, strtab),
            (6, symtab), // DT_HASH, DT_STRTAB, DT_SYMTAB
            (7, rela),
            (8, hash - rela),
            (9, 24), // DT_RELA, DT_RELASZ, DT_RELAENT
            (10, strings.len() as u64),
            (11, 24), // DT_STRSZ, DT_SYMENT
            (24, 0),
            (0, 0), // DT_BIND_NOW, DT_NULL
        ]);
        for (tag, value) in tags {
            data.extend(tag.to_le_bytes());
            data.extend(value.to_le_bytes());
        }
        Some(start..data.len())
    }
}
