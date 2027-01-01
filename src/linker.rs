//! Link x86-64 ELF objects in command-line order. Keep offsets relative to
//! their segments until all input sections and import stubs have been placed.

mod archive;
mod debug;
mod dynamic;
mod input;
mod library;

use crate::hash::{HashMap, HashSet};
use crate::{codegen, elf};
use std::fmt;

#[derive(Clone, Copy)]
enum Address {
    Code(usize),
    Data(usize),
    Bss(usize),
    Absolute(usize),
}

impl Address {
    fn offset(self, delta: usize) -> Self {
        match self {
            Self::Code(n) => Self::Code(n + delta),
            Self::Data(n) => Self::Data(n + delta),
            Self::Bss(n) => Self::Bss(n + delta),
            Self::Absolute(_) => unreachable!("section base"),
        }
    }

    fn value(self, data: u64, bss: u64) -> u64 {
        match self {
            Self::Code(n) => elf::CODE_ADDR + n as u64,
            Self::Data(n) => data + n as u64,
            Self::Bss(n) => bss + n as u64,
            Self::Absolute(n) => n as u64,
        }
    }
}

#[derive(Clone, Copy)]
struct ObjectName<'a> {
    path: &'a str,
    member: Option<&'a str>,
}

impl fmt::Display for ObjectName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.path)?;
        if let Some(member) = self.member {
            write!(f, "({member})")?;
        }
        Ok(())
    }
}

struct Definition<'a> {
    address: Address,
    kind: u8,
    size: usize,
    file: ObjectName<'a>,
}

#[derive(Clone, Copy)]
enum Target<'a> {
    Local(Address),
    Named(&'a str, u8),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Relocation {
    Absolute64,
    Pc32,
    Plt32,
    GotPcRel,
    Unsigned32,
    Signed32,
}

struct Fixup<'a> {
    at: Address,
    target: Target<'a>,
    kind: Relocation,
    addend: i64,
}

#[derive(Default)]
struct Linker<'a> {
    code: Vec<u8>,
    data: Vec<u8>,
    bss: usize,
    definitions: HashMap<&'a str, Definition<'a>>,
    undefined: HashSet<&'a str>,
    fixups: Vec<Fixup<'a>>,
    debug: debug::Debug<'a>,
}

pub fn link<'a>(
    inputs: &[(&'a str, &'a [u8])],
    libraries: &[&'static str],
    groups: &[std::ops::Range<usize>],
) -> Result<Vec<u8>, String> {
    let mut linker = Linker::default();
    // The startup code calls main even when no object refers to it.
    linker.undefined.insert("main");
    let mut groups = groups.iter().peekable();
    for (index, &(path, bytes)) in inputs.iter().enumerate() {
        if path.ends_with(".a") {
            linker.archive(path, bytes)?;
        } else {
            let file = ObjectName { path, member: None };
            linker
                .add(file, bytes)
                .map_err(|e| format!("{file}: {e}"))?;
        }
        // Ordinary objects enter once, at their original position. A
        // later member may introduce a reference to an earlier archive.
        if let Some(group) = groups.next_if(|range| range.end == index + 1) {
            loop {
                let before = linker.definitions.len();
                for &(path, bytes) in &inputs[group.clone()] {
                    if path.ends_with(".a") {
                        linker.archive(path, bytes)?;
                    }
                }
                if before == linker.definitions.len() {
                    break;
                }
            }
        }
    }
    linker.finish(libraries)
}

impl<'a> Linker<'a> {
    fn slot(&mut self, size: usize, align: usize) -> usize {
        let start = self.data.len().next_multiple_of(align);
        self.data.resize(start + size, 0);
        start
    }

    fn finish(mut self, libraries: &[&'static str]) -> Result<Vec<u8>, String> {
        let main = self
            .definitions
            .get("main")
            .filter(|d| d.kind == 2 && matches!(d.address, Address::Code(_)))
            .ok_or("no 'main' function defined")?
            .address
            .value(0, 0);
        let debug = !self.debug.is_empty();
        if debug {
            self.debug.symbols(&self.definitions);
        }
        let stubs = self.code.len();
        let mut imports = dynamic::Imports::default();
        for fixup in std::mem::take(&mut self.fixups) {
            let mut address = match fixup.target {
                Target::Local(a) => a,
                Target::Named(name, kind) => {
                    if !self.definitions.contains_key(name) {
                        imports.add(&mut self, name, libraries)?;
                    }
                    let def = &self.definitions[name];
                    if (kind != 0 && def.kind != 0 && def.kind != kind)
                        || (fixup.kind == Relocation::Plt32 && def.kind == 1)
                    {
                        return Err(format!("conflicting symbol types for '{name}'"));
                    }
                    def.address
                }
            };
            // GOTPCREL, GOTPCRELX and REX_GOTPCRELX all permit an actual
            // pointer slot. No instruction relaxation is necessary.
            let mut kind = fixup.kind;
            if kind == Relocation::GotPcRel {
                let slot = Address::Data(self.slot(8, 8));
                self.fixups.push(Fixup {
                    at: slot,
                    target: Target::Local(address),
                    kind: Relocation::Absolute64,
                    addend: 0,
                });
                address = slot;
                kind = Relocation::Pc32;
            }
            self.fixups.push(Fixup {
                target: Target::Local(address),
                kind,
                ..fixup
            });
        }
        let start = if imports.is_empty() {
            None
        } else {
            if !self.definitions.contains_key("__libc_start_main") {
                imports.add(&mut self, "__libc_start_main", libraries)?;
            }
            let start = &self.definitions["__libc_start_main"];
            if !matches!(start.address, Address::Code(_)) || start.kind != 2 {
                return Err("invalid definition of '__libc_start_main'".into());
            }
            Some(start.address.value(0, 0))
        };
        let stubs = stubs..self.code.len();
        self.code.extend(codegen::startup(main, start));
        let entry = elf::CODE_ADDR + stubs.end as u64;
        let data = (elf::CODE_ADDR + self.code.len() as u64).next_multiple_of(elf::PAGE_SIZE);
        let tables = imports.write(&mut self.data, data, debug);
        let bss = (data + self.data.len() as u64).next_multiple_of(elf::PAGE_SIZE);
        for fixup in self.fixups {
            let Target::Local(address) = fixup.target else {
                unreachable!()
            };
            let value = i128::from(address.value(data, bss)) + i128::from(fixup.addend);
            let place = i128::from(fixup.at.value(data, bss));
            let dst = match fixup.at {
                Address::Code(n) => &mut self.code[n..],
                Address::Data(n) => &mut self.data[n..],
                _ => unreachable!("relocation in uninitialized storage"),
            };
            const RANGE: &str = "relocation out of range";
            match fixup.kind {
                Relocation::Absolute64 => dst[..8]
                    .copy_from_slice(&u64::try_from(value).map_err(|_| RANGE)?.to_le_bytes()),
                Relocation::Pc32 | Relocation::Plt32 => dst[..4].copy_from_slice(
                    &i32::try_from(value - place)
                        .map_err(|_| RANGE)?
                        .to_le_bytes(),
                ),
                Relocation::Unsigned32 => dst[..4]
                    .copy_from_slice(&u32::try_from(value).map_err(|_| RANGE)?.to_le_bytes()),
                Relocation::Signed32 => dst[..4]
                    .copy_from_slice(&i32::try_from(value).map_err(|_| RANGE)?.to_le_bytes()),
                Relocation::GotPcRel => unreachable!("GOT slots already allocated"),
            }
        }
        let dynamic = tables.as_ref().map(|t| t.dynamic.clone());
        let image = elf::linked(&self.code, &self.data, self.bss, entry, dynamic);
        if !debug {
            return Ok(image);
        }
        self.debug.write(
            image,
            &debug::Layout {
                code: self.code.len(),
                stubs,
                data,
                data_len: self.data.len(),
                bss,
                bss_len: self.bss,
                tables,
            },
            &self.definitions,
        )
    }
}
