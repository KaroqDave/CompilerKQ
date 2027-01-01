//! Link x86-64 ELF objects in command-line order. Keep offsets relative to
//! their segments until all input sections and import stubs have been placed.

mod archive;
mod debug;
mod dynamic;
mod input;
mod library;
mod relocatable;
pub mod search;
mod unwind;

use crate::hash::{HashMap, HashSet};
use crate::{codegen, elf};
use std::fmt;
use std::ops::Range;
use std::path::PathBuf;

pub use relocatable::combine;

#[derive(Default)]
pub struct Options {
    pub libraries: Vec<Shared>,
    pub groups: Vec<Group>,
    /// Archives whose members are all linked, needed or not.
    pub whole_archives: Vec<Range<usize>>,
    /// Symbols that archives must provide even without a reference.
    pub undefined: Vec<String>,
    pub export_dynamic: bool,
    pub rpath: Vec<String>,
    /// Where to look first for what shared libraries need.
    pub rpath_link: Vec<String>,
    /// The output's directory, which $ORIGIN stands for.
    pub origin: PathBuf,
    /// Write DT_RPATH, which takes precedence over LD_LIBRARY_PATH.
    pub old_rpath: bool,
    /// Keep the first definition of a name instead of reporting the second.
    pub multiple_definitions: bool,
    /// Leave debugging information out of the executable.
    pub strip: bool,
    /// Combine the inputs into one object instead of an executable.
    pub relocatable: bool,
}

impl Options {
    /// Whether the output depends on more than the program's own code. A
    /// program without undefined symbols otherwise needs no linker.
    pub fn needs_objects(&self) -> bool {
        self.relocatable
            || !self.undefined.is_empty()
            || self.libraries.iter().any(Shared::required)
    }
}

/// Archives to search repeatedly, as a range of the input files.
pub struct Group {
    pub inputs: Range<usize>,
    /// The number of shared libraries before the end of the group.
    pub libraries: usize,
}

/// A shared library and the number of input files before it.
pub struct Shared {
    pub path: PathBuf,
    /// What the loader looks for if the library does not say.
    pub name: String,
    /// Set for the system libraries that kqcc knows by name.
    pub soname: Option<&'static str>,
    pub as_needed: bool,
    pub position: usize,
}

impl Shared {
    /// Loading another library can have effects of its own. Leave out the
    /// C library's parts if the program imports nothing at all.
    fn required(&self) -> bool {
        self.soname.is_none() && !self.as_needed
    }
}

#[derive(Clone, Copy)]
enum Address {
    Code(usize),
    Data(usize),
    Bss(usize),
    Absolute(usize),
    /// In the image that initializes the storage of each thread.
    Thread(usize),
}

impl Address {
    fn offset(self, delta: usize) -> Self {
        match self {
            Self::Code(n) => Self::Code(n + delta),
            Self::Data(n) => Self::Data(n + delta),
            Self::Bss(n) => Self::Bss(n + delta),
            Self::Thread(n) => Self::Thread(n + delta),
            Self::Absolute(_) => unreachable!("section base"),
        }
    }

    fn value(self, data: u64, bss: u64) -> u64 {
        match self {
            Self::Code(n) => elf::CODE_ADDR + n as u64,
            Self::Data(n) => data + n as u64,
            Self::Bss(n) => bss + n as u64,
            Self::Absolute(n) => n as u64,
            Self::Thread(n) => n as u64, // debuggers and the loader add the rest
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
    size: u64,
    // Hidden symbols cannot be exported.
    visible: bool,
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
    // Offsets from the thread pointer, directly or in a slot.
    Thread32,
    Thread64,
    ThreadSlot,
}

impl Relocation {
    fn thread(self) -> bool {
        matches!(self, Self::Thread32 | Self::Thread64 | Self::ThreadSlot)
    }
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
    thread: Vec<u8>,
    thread_align: usize,
    definitions: HashMap<&'a str, Definition<'a>>,
    undefined: HashSet<&'a str>,
    multiple_definitions: bool,
    fixups: Vec<Fixup<'a>>,
    debug: debug::Debug<'a>,
    unwind: unwind::Unwind,
}

pub struct Linked {
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
    /// Address, size, name and file of every symbol, if asked for.
    pub map: String,
}

// BusyBox's makefiles call an empty archive built-in.o.
fn is_archive(path: &str, bytes: &[u8]) -> bool {
    path.ends_with(".a") || bytes.starts_with(b"!<arch>\n")
}

pub fn link<'a>(
    inputs: &[(&'a str, &'a [u8])],
    options: &'a Options,
    map: bool,
) -> Result<Linked, String> {
    let mut linker = Linker {
        multiple_definitions: options.multiple_definitions,
        ..Linker::default()
    };
    // The startup code calls main even when no object refers to it.
    linker.undefined.insert("main");
    linker
        .undefined
        .extend(options.undefined.iter().map(String::as_str));
    let mut imports = dynamic::Imports::new(&options.libraries);
    let mut groups = options.groups.iter().peekable();
    for (index, &(path, bytes)) in inputs.iter().enumerate() {
        let whole = |index| options.whole_archives.iter().any(|r| r.contains(&index));
        if is_archive(path, bytes) {
            imports.before(index)?;
            linker.archive(path, bytes, whole(index), &imports)?;
        } else {
            let file = ObjectName { path, member: None };
            linker
                .add(file, bytes)
                .map_err(|e| format!("{file}: {e}"))?;
        }
        // Ordinary objects enter once, at their original position. A
        // later member may introduce a reference to an earlier archive.
        if let Some(group) = groups.next_if(|group| group.inputs.end == index + 1) {
            // Libraries after the last archive can need its members too.
            imports.first(group.libraries)?;
            loop {
                let before = linker.definitions.len();
                for index in group.inputs.clone() {
                    let (path, bytes) = inputs[index];
                    if is_archive(path, bytes) && !whole(index) {
                        linker.archive(path, bytes, false, &imports)?;
                    }
                }
                if before == linker.definitions.len() {
                    break;
                }
            }
        }
    }
    linker.finish(imports, options, map)
}

impl<'a> Linker<'a> {
    fn slot(&mut self, size: usize, align: usize) -> usize {
        let start = self.data.len().next_multiple_of(align);
        self.data.resize(start + size, 0);
        start
    }

    fn finish(
        mut self,
        mut imports: dynamic::Imports<'a>,
        options: &Options,
        map: bool,
    ) -> Result<Linked, String> {
        let main = self
            .definitions
            .get("main")
            .filter(|d| d.kind == 2 && matches!(d.address, Address::Code(_)))
            .ok_or("no 'main' function defined")?
            .address
            .value(0, 0);
        let debug = !options.strip && !self.debug.is_empty();
        if debug {
            self.debug.symbols(&self.definitions);
        }
        let stubs = self.code.len();
        // The image is part of the data. Its end is where each thread has
        // its pointer, as the alignment of the two is the same.
        let thread = std::mem::take(&mut self.thread);
        let thread_align = self.thread_align.max(1);
        let image = self.slot(thread.len(), thread_align);
        self.data[image..].copy_from_slice(&thread);
        let thread_size = thread.len().next_multiple_of(thread_align);
        for fixup in std::mem::take(&mut self.fixups) {
            let mut address = match fixup.target {
                Target::Local(a) => a,
                Target::Named(name, kind) => {
                    if !self.definitions.contains_key(name) {
                        imports.add(&mut self, name)?;
                    }
                    let def = &self.definitions[name];
                    if (kind != 0 && def.kind != 0 && def.kind != kind)
                        || (fixup.kind == Relocation::Plt32 && def.kind == 1)
                    {
                        return Err(format!("conflicting symbol types for '{name}'"));
                    }
                    if fixup.kind != Relocation::Plt32 && imports.protected(name) {
                        return Err(format!(
                            "unsupported address of protected function '{name}'"
                        ));
                    }
                    def.address
                }
            };
            // GOTPCREL, GOTPCRELX and REX_GOTPCRELX all permit an actual
            // pointer slot. No instruction relaxation is necessary.
            let mut kind = fixup.kind;
            if let Address::Thread(n) = address {
                if !kind.thread() {
                    return Err("unsupported reference to thread-local storage".into());
                }
                // Negative, because the storage is below the pointer.
                address = Address::Absolute(n.wrapping_sub(thread_size));
            } else if kind.thread() {
                return Err("thread-local reference to another kind of object".into());
            }
            let at = match fixup.at {
                Address::Thread(n) => Address::Data(image + n),
                at => at,
            };
            if matches!(kind, Relocation::GotPcRel | Relocation::ThreadSlot) {
                let slot = Address::Data(self.slot(8, 8));
                self.fixups.push(Fixup {
                    at: slot,
                    target: Target::Local(address),
                    kind: if kind == Relocation::ThreadSlot {
                        Relocation::Thread64
                    } else {
                        Relocation::Absolute64
                    },
                    addend: 0,
                });
                address = slot;
                kind = Relocation::Pc32;
            }
            self.fixups.push(Fixup {
                target: Target::Local(address),
                kind,
                at,
                ..fixup
            });
        }
        let mut warnings = Vec::new();
        // The loader allocates thread-local storage, so it has to run.
        let start = if imports.is_empty()
            && thread.is_empty()
            && !options.libraries.iter().any(Shared::required)
        {
            None
        } else {
            if !self.definitions.contains_key("__libc_start_main") {
                imports.add(&mut self, "__libc_start_main")?;
            }
            let start = &self.definitions["__libc_start_main"];
            if !matches!(start.address, Address::Code(_)) || start.kind != 2 {
                return Err("invalid definition of '__libc_start_main'".into());
            }
            let start = start.address.value(0, 0);
            warnings = imports.export(&self.definitions, options)?;
            if let Some(file) = self.unwind.incomplete.take() {
                warnings.push(format!(
                    "kqcc: warning: {file}: unsupported kind of address in section \
                     '.eh_frame' (unwinding stops at its functions)"
                ));
            }
            Some(start)
        };
        // Only the C library has use for the index.
        let unwind = start.and_then(|_| self.unwind.reserve(&mut self.data));
        let stubs = stubs..self.code.len();
        self.code.extend(codegen::startup(main, start));
        let entry = elf::CODE_ADDR + stubs.end as u64;
        let data = (elf::CODE_ADDR + self.code.len() as u64).next_multiple_of(elf::PAGE_SIZE);
        let tables = imports.write(&mut self.data, &mut self.fixups, data, options, debug);
        let bss = (data + self.data.len() as u64).next_multiple_of(elf::PAGE_SIZE);
        let map = if map {
            self.map(data, bss, data + image as u64)
        } else {
            String::new()
        };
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
                Relocation::Thread32 => dst[..4].copy_from_slice(
                    &i32::try_from(value as u64 as i64)
                        .map_err(|_| RANGE)?
                        .to_le_bytes(),
                ),
                Relocation::Thread64 => dst[..8].copy_from_slice(&(value as u64).to_le_bytes()),
                Relocation::GotPcRel | Relocation::ThreadSlot => {
                    unreachable!("GOT slots already allocated")
                }
            }
        }
        if let Some(index) = unwind.clone() {
            self.unwind.write(&mut self.data, index)?;
        }
        let dynamic = tables.as_ref().map(|t| t.dynamic.clone());
        let interpreter = elf::interpreter_at(unwind.is_some());
        let segment =
            (!thread.is_empty()).then(|| [image, thread.len(), thread_align].map(|n| n as u64));
        let bytes = elf::linked(
            &self.code, &self.data, self.bss, entry, dynamic, segment, unwind,
        );
        let bytes = self.debug.write(
            bytes,
            &debug::Layout {
                code: self.code.len(),
                stubs,
                data,
                data_len: self.data.len(),
                thread: image..image + thread.len(),
                thread_align,
                bss,
                bss_len: self.bss,
                tables,
                interpreter,
            },
            &self.definitions,
            debug,
        )?;
        Ok(Linked {
            bytes,
            warnings,
            map,
        })
    }

    // `thread` is the address of the image for thread-local storage.
    fn map(&self, data: u64, bss: u64, thread: u64) -> String {
        let address = |def: &Definition| match def.address {
            Address::Thread(n) => thread + n as u64,
            address => address.value(data, bss),
        };
        let mut symbols = self
            .definitions
            .iter()
            .map(|(name, def)| (address(def), *name, def))
            .collect::<Vec<_>>();
        symbols.sort_unstable_by_key(|&(address, name, _)| (address, name));
        symbols
            .iter()
            .map(|(address, name, def)| {
                format!("{address:#018x} {:#10x} {name} {}\n", def.size, def.file)
            })
            .collect()
    }
}
