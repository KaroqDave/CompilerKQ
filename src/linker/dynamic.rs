//! Eager dynamic imports. Only writable slots and copies need loader
//! relocations. All references in executable pages are fixed at link time.

use super::library::{Export, Library, Location, Version};
use super::{Address, Definition, Fixup, Linker, ObjectName, Relocation, Target};
use crate::hash::HashMap;
use crate::{codegen, object};
use std::ops::Range;
use std::path::Path;

#[derive(Default)]
pub(super) struct Imports {
    libraries: Vec<Library>,
    versions: Vec<Version>,
    // Copied objects, by library and location.
    copies: HashMap<(usize, Location), usize>,
    entries: Vec<Import>,
}

/// Where the loader's string table and dynamic table are in the data.
pub(super) struct Tables {
    pub strings: Range<usize>,
    pub dynamic: Range<usize>,
}

struct Import {
    name: String,
    slot: usize,
    binding: Binding,
    size: usize,
    version: u16,
}

enum Binding {
    Function(u64),
    Copy,
    Alias,
}

impl Imports {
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
        let library = Library::open(&path, soname, &mut self.versions)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        self.libraries.push(library);
        Ok(())
    }

    // The first library that exports a name wins, as it does at run time.
    fn find(&self, name: &str) -> Result<Option<(usize, Export)>, String> {
        for (i, library) in self.libraries.iter().enumerate() {
            if let Some(export) = library.find(name)? {
                return Ok(Some((i, export)));
            }
        }
        Ok(None)
    }

    pub(super) fn add<'a>(
        &mut self,
        linker: &mut Linker<'a>,
        name: &'a str,
        libraries: &[&'static str],
    ) -> Result<(), String> {
        if self.libraries.is_empty() {
            for &library in libraries {
                self.library(library)?;
            }
            self.library("libc.so.6")?;
        }
        let wrapper = name == "atexit";
        let symbol = if wrapper { "__cxa_atexit" } else { name };
        let (library, export) = self
            .find(symbol)?
            .ok_or_else(|| format!("undefined reference to '{name}'"))?;
        let (address, kind) = if let Some(location) = export.object {
            let slot = self.copy_object(linker, (library, location), symbol)?;
            (Address::Data(slot), 1)
        } else {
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
                name: symbol.to_owned(),
                slot,
                binding: Binding::Function(if wrapper { 0 } else { stub.value(0, 0) }),
                size: 0,
                version: export.version,
            });
            (stub, 2)
        };
        linker.definitions.insert(
            name,
            Definition {
                address,
                kind,
                size: 0,
                file: ObjectName {
                    path: "shared library",
                    member: None,
                },
            },
        );
        Ok(())
    }

    fn copy_object(
        &mut self,
        linker: &mut Linker<'_>,
        object: (usize, Location),
        symbol: &str,
    ) -> Result<usize, String> {
        if let Some(&slot) = self.copies.get(&object) {
            return Ok(slot);
        }
        let library = &self.libraries[object.0];
        let mut names = Vec::new();
        let mut size = None;
        for (index, name) in library.aliases(object.1)? {
            // Skip old versions and names that an earlier library defines.
            let Some((owner, export)) = self.find(name)? else {
                continue;
            };
            if owner != object.0 || export.symbol != index {
                continue;
            }
            // A single copy can only represent aliases of the same size.
            let same = library.size(index)?;
            size = Some(if size.is_none_or(|size| size == same) {
                same
            } else {
                0
            });
            names.push((name.to_owned(), export.version));
        }
        let size = size.unwrap_or(0);
        if size == 0 {
            return Err(format!("unknown size of imported object '{symbol}'"));
        }
        // libc may initialise a variable through an alias the program
        // never names (e.g. __environ for environ). Publish every name
        // at the same address, with just one R_X86_64_COPY.
        let slot = linker.slot(size, 64);
        self.copies.insert(object, slot);
        for (name, version) in names {
            if linker.definitions.contains_key(name.as_str()) {
                continue;
            }
            let binding = if name == symbol {
                Binding::Copy
            } else {
                Binding::Alias
            };
            self.entries.push(Import {
                name,
                slot,
                binding,
                size,
                version,
            });
        }
        Ok(slot)
    }

    pub(super) fn write(self, data: &mut Vec<u8>, base: u64, debug: bool) -> Option<Tables> {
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
            tags.push((1, string(lib.soname) as u64)); // DT_NEEDED
        }

        data.resize(data.len().next_multiple_of(8), 0);
        let symtab = base + data.len() as u64;
        data.extend([0; 24]);
        for entry in &self.entries {
            // A nonzero value on an undefined function makes its PLT entry
            // the canonical address for function pointers across libraries.
            let (info, section, value) = match entry.binding {
                Binding::Function(stub) => (0x12, 0, stub),
                Binding::Copy | Binding::Alias => (0x11, 1, base + entry.slot as u64),
            };
            object::symbol(
                data,
                string(&entry.name) as u32,
                info,
                section,
                value as usize,
                entry.size,
            );
        }
        let rela = base + data.len() as u64;
        for (i, entry) in self.entries.iter().enumerate() {
            let kind = match entry.binding {
                Binding::Function(_) => 7, // JUMP_SLOT
                Binding::Copy => 5,        // COPY
                Binding::Alias => continue,
            };
            object::relocation(data, base as usize + entry.slot, i as u32 + 1, kind, 0);
        }
        let hash = base + data.len() as u64;
        // A single SysV hash bucket, chaining the small set of imports.
        let n = self.entries.len() as u32;
        for word in [1, n + 1, 1, 0].into_iter().chain(2..=n).chain([0]) {
            data.extend(word.to_le_bytes());
        }
        let indices: Vec<_> = self.entries.iter().map(|e| e.version).collect();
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
            for library in self.libraries.iter().map(|l| l.soname) {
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
        if debug {
            // The loader stores the list of loaded libraries here.
            tags.push((21, 0)); // DT_DEBUG
        }
        let strings_at = data.len();
        let strtab = base + strings_at as u64;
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
        Some(Tables {
            strings: strings_at..start,
            dynamic: start..data.len(),
        })
    }
}
