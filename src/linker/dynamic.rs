//! Eager dynamic imports. Only writable slots and copies need loader
//! relocations. All references in executable pages are fixed at link time.

use super::library::{Export, Library, Location, Version};
use super::{
    Address, Definition, Fixup, Linker, ObjectName, Options, Relocation, Shared, Target, search,
};
use crate::hash::{HashMap, HashSet};
use crate::{codegen, elf, object};
use std::ops::Range;
use std::path::Path;

#[derive(Default)]
pub(super) struct Imports<'a> {
    // Libraries from the command line that have not been read yet.
    pending: &'a [Shared],
    read: usize,
    complete: bool,
    // Whether to load each library even if the program does not use it.
    kept: Vec<bool>,
    libraries: Vec<Library>,
    // What the loader adds for those, which can also use the program.
    indirect: Vec<Library>,
    versions: Vec<Version>,
    // Copied objects, by library and location.
    copies: HashMap<(usize, Location), usize>,
    // Functions that their library calls and compares without the loader.
    protected: HashSet<&'a str>,
    entries: Vec<Import>,
    exports: Vec<(&'a str, Exported)>,
}

struct Exported {
    address: Address,
    kind: u8,
    size: u64,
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

impl<'a> Imports<'a> {
    pub(super) fn new(libraries: &'a [Shared]) -> Self {
        Self {
            pending: libraries,
            ..Self::default()
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn library(
        &mut self,
        path: &Path,
        soname: Option<&str>,
        name: &str,
        as_needed: bool,
    ) -> Result<(), String> {
        let library = Library::open(path, soname, name, self.libraries.len(), &mut self.versions)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        // The loader knows a library by its soname, so one is enough.
        let known = self.libraries.iter();
        if let Some(i) = known.map(|l| &l.soname).position(|s| *s == library.soname) {
            self.kept[i] |= !as_needed;
            return Ok(());
        }
        self.libraries.push(library);
        self.kept.push(!as_needed);
        Ok(())
    }

    /// Read the libraries that come before an input file.
    pub(super) fn before(&mut self, index: usize) -> Result<(), String> {
        let count = self.pending.partition_point(|l| l.position <= index);
        self.first(self.read + count)
    }

    /// Read libraries until so many of the command line have been read.
    pub(super) fn first(&mut self, count: usize) -> Result<(), String> {
        while self.read < count {
            let Some((library, rest)) = self.pending.split_first() else {
                break;
            };
            self.pending = rest;
            self.read += 1;
            self.library(
                &library.path,
                library.soname,
                &library.name,
                library.as_needed,
            )?;
        }
        Ok(())
    }

    fn all(&mut self) -> Result<(), String> {
        if !std::mem::replace(&mut self.complete, true) {
            self.before(usize::MAX)?;
            const LIBC: &str = "libc.so.6";
            let path = search::system_library(LIBC).ok_or("cannot find libc.so.6")?;
            self.library(&path, Some(LIBC), LIBC, false)?;
        }
        Ok(())
    }

    /// Whether a library read so far exports the name.
    pub(super) fn provides(&self, name: &str) -> Result<bool, String> {
        Ok(self.find(name)?.is_some())
    }

    /// Whether an imported function has another address in its library than
    /// the program's stub.
    pub(super) fn protected(&self, name: &str) -> bool {
        self.protected.contains(name)
    }

    /// Whether a library read so far cannot do without the name.
    pub(super) fn needs(&self, name: &str) -> bool {
        self.libraries.iter().any(|library| library.needs(name))
    }

    // A library that is only loaded as needed can also be needed by another
    // one that does not name it.
    fn keep_for_libraries(
        &mut self,
        definitions: &HashMap<&'a str, Definition<'a>>,
    ) -> Result<(), String> {
        let mut index = 0;
        while index < self.libraries.len() {
            if self.kept[index] || !self.completes_another(index, definitions)? {
                index += 1;
            } else {
                // Its own references can need an earlier one.
                self.kept[index] = true;
                index = 0;
            }
        }
        Ok(())
    }

    fn completes_another(
        &self,
        index: usize,
        definitions: &HashMap<&'a str, Definition<'a>>,
    ) -> Result<bool, String> {
        let (earlier, library) = (&self.libraries[..index], &self.libraries[index]);
        let kept = || self.libraries.iter().zip(&self.kept).filter(|(_, k)| **k);
        if kept().any(|(other, _)| other.needed.contains(&library.soname)) {
            return Ok(false);
        }
        for name in kept().flat_map(|(other, _)| other.required()) {
            if !library.defines(name)? || definitions.get(name).is_some_and(|d| d.visible) {
                continue;
            }
            let mut first = true;
            for other in earlier {
                first = first && !other.defines(name)?;
            }
            if first {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // Read what the loader adds to the libraries of the program. It returns a
    // warning for each one that it cannot find.
    fn load_needed(&mut self, options: &Options) -> Vec<String> {
        let mut warnings = Vec::new();
        let environment: Vec<_> = std::env::var("LD_LIBRARY_PATH").into_iter().collect();
        let direct = self.libraries.len();
        let mut queue: Vec<_> = (0..direct).filter(|&i| self.kept[i]).collect();
        let names = queue.iter().map(|&i| self.libraries[i].soname.clone());
        let mut known = names.collect::<HashSet<_>>();
        let mut next = 0;
        while let Some(&index) = queue.get(next) {
            next += 1;
            let mut found = Vec::new();
            let library = match index.checked_sub(direct) {
                Some(index) => &self.indirect[index],
                None => &self.libraries[index],
            };
            for name in &library.needed {
                // Programs do not replace symbols of the loader itself.
                if name.starts_with("ld-linux") || !known.insert(name.clone()) {
                    continue;
                }
                if let Some(index) = self.libraries.iter().position(|l| l.soname == *name) {
                    queue.push(index);
                    continue;
                }
                let lists = [
                    (&options.rpath_link[..], options.origin.as_path()),
                    (&options.rpath, &options.origin),
                    (&environment, Path::new("")),
                    (&library.directories, &library.origin),
                ];
                let open = |path: &Path| Library::open(path, None, name, 0, &mut Vec::new()).ok();
                if let Some(library) = search::needed(name, &lists, open) {
                    queue.push(direct + self.indirect.len() + found.len());
                    found.push(library);
                } else {
                    warnings.push(format!(
                        "kqcc: warning: cannot find '{name}', which '{}' needs \
                         (try -Wl,-rpath-link,<dir>)",
                        library.soname
                    ));
                }
            }
            self.indirect.append(&mut found);
        }
        warnings
    }

    /// Let libraries find the program's own symbols. A program that defines
    /// malloc or a callback replaces or completes what the libraries use.
    pub(super) fn export(
        &mut self,
        definitions: &HashMap<&'a str, Definition<'a>>,
        options: &Options,
    ) -> Result<Vec<String>, String> {
        self.keep_for_libraries(definitions)?;
        let warnings = self.load_needed(options);
        for (&name, def) in definitions.iter().filter(|(_, def)| def.visible) {
            let mut wanted = options.export_dynamic;
            for library in self.libraries.iter().chain(&self.indirect) {
                wanted = wanted || library.refers(name) || library.defines(name)?;
            }
            if wanted {
                let exported = Exported {
                    address: def.address,
                    kind: def.kind,
                    size: def.size,
                };
                self.exports.push((name, exported));
            }
        }
        self.exports.sort_unstable_by_key(|(name, _)| *name);
        Ok(warnings)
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

    pub(super) fn add(&mut self, linker: &mut Linker<'a>, name: &'a str) -> Result<(), String> {
        self.all()?;
        let wrapper = name == "atexit";
        let symbol = if wrapper { "__cxa_atexit" } else { name };
        let (library, export) = self
            .find(symbol)?
            .ok_or_else(|| format!("undefined reference to '{name}'"))?;
        self.kept[library] = true;
        if export.protected {
            // The library would keep using its original of a copied object.
            if export.object.is_some() {
                return Err(format!("unsupported import of protected object '{name}'"));
            }
            self.protected.insert(name);
        }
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
            // The loader warns about an address for a protected function.
            let canonical = if wrapper || export.protected {
                0
            } else {
                stub.value(0, 0)
            };
            self.entries.push(Import {
                name: symbol.to_owned(),
                slot,
                binding: Binding::Function(canonical),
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
                visible: false,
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
            if owner != object.0 || export.symbol != index || export.protected {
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
        if size as u64 > library.room(object.1) {
            return Err(format!("imported object '{symbol}' outside section"));
        }
        // libc may initialise a variable through an alias the program
        // never names (e.g. __environ for environ). Publish every name
        // at the same address, with just one R_X86_64_COPY.
        let align = library.alignment(object.1).max(64);
        if !align.is_power_of_two() || align > elf::PAGE_SIZE {
            return Err(format!(
                "unsupported alignment {align} of imported object '{symbol}'"
            ));
        }
        let slot = linker.slot(size, align as usize);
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

    pub(super) fn write(
        self,
        data: &mut Vec<u8>,
        fixups: &mut Vec<Fixup<'a>>,
        base: u64,
        options: &Options,
        debug: bool,
    ) -> Option<Tables> {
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
        for (lib, _) in self.libraries.iter().zip(&self.kept).filter(|(_, k)| **k) {
            tags.push((1, string(&lib.soname) as u64)); // DT_NEEDED
        }
        if !options.rpath.is_empty() {
            let tag = if options.old_rpath { 15 } else { 29 }; // DT_RPATH, DT_RUNPATH
            tags.push((tag, string(&options.rpath.join(":")) as u64));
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
        for (name, symbol) in &self.exports {
            let section = match symbol.address {
                Address::Absolute(_) => 0xfff1,
                _ => 1,
            };
            // The addresses are final once all sections have been placed.
            fixups.push(Fixup {
                at: Address::Data(data.len() + 8),
                target: Target::Local(symbol.address),
                kind: Relocation::Absolute64,
                addend: 0,
            });
            let info = 0x10 | symbol.kind;
            let size = symbol.size as usize;
            object::symbol(data, string(name) as u32, info, section, 0, size);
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
        if self.exports.is_empty() {
            // A single SysV hash bucket, chaining the small set of imports.
            let n = self.entries.len() as u32;
            for word in [1, n + 1, 1, 0].into_iter().chain(2..=n).chain([0]) {
                data.extend(word.to_le_bytes());
            }
        } else {
            let imports = self.entries.iter().map(|e| e.name.as_str());
            let names = imports.chain(self.exports.iter().map(|e| e.0)).collect();
            hash_table(data, names);
        }
        let mut indices: Vec<_> = self.entries.iter().map(|e| e.version).collect();
        // The program's own symbols have no version.
        indices.extend(self.exports.iter().map(|_| 1));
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
            for (i, library) in self.libraries.iter().enumerate() {
                let library = (i, library.soname.as_str());
                let needed: Vec<_> = self
                    .versions
                    .iter()
                    .enumerate()
                    .filter(|(i, v)| v.library == library.0 && indices.contains(&(*i as u16 + 2)))
                    .collect();
                if needed.is_empty() {
                    continue;
                }
                count += 1;
                // Each Elf64_Verneed is followed by its Elf64_Vernaux records.
                last = data.len();
                data.extend(1u16.to_le_bytes());
                data.extend((needed.len() as u16).to_le_bytes());
                data.extend((string(library.1) as u32).to_le_bytes());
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

// Each symbol of each library looks here first when the program starts.
fn hash_table(data: &mut Vec<u8>, names: Vec<&str>) {
    let count = names.len() / 2 + 1;
    let mut buckets = vec![0u32; count];
    let mut chains = vec![0u32; names.len() + 1];
    for (i, name) in names.iter().enumerate() {
        let hash = name.bytes().fold(0u32, |hash, byte| {
            let hash = (hash << 4).wrapping_add(byte.into());
            let high = hash & 0xf000_0000;
            (hash ^ high >> 24) & !high
        });
        let first = &mut buckets[hash as usize % count];
        chains[i + 1] = std::mem::replace(first, i as u32 + 1);
    }
    let sizes = [count as u32, chains.len() as u32];
    for word in sizes.iter().chain(&buckets).chain(&chains) {
        data.extend(word.to_le_bytes());
    }
}
