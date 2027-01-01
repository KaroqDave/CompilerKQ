//! Look up symbols in a shared library. libc takes megabytes, but its
//! symbol tables are small, so read only those.
use super::input::{SHT_STRTAB, check_header, half, long, name, slice, word};
use crate::hash::HashMap;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

const SHT_DYNAMIC: u32 = 6;
const SHT_DYNSYM: u32 = 11;
const SHT_GNU_HASH: u32 = 0x6fff_fff6;
const SHT_GNU_VERDEF: u32 = 0x6fff_fffd;
const SHT_GNU_VERSYM: u32 = 0x6fff_ffff;
const SYMBOL: usize = 24;

pub(super) struct Version {
    /// The library's place in the list of all libraries.
    pub library: usize,
    pub name: String,
    pub hash: u32,
}

/// Where a library keeps an object. Aliases share the location.
pub(super) type Location = (u16, u64);

pub(super) struct Export {
    pub symbol: usize,
    pub object: Option<Location>,
    /// The library always uses its own definition.
    pub protected: bool,
    pub version: u16,
}

pub(super) struct Library {
    pub soname: String,
    /// The libraries that the loader adds for this one, and the directories
    /// where it looks for them first.
    pub needed: Vec<String>,
    pub directories: Vec<String>,
    /// The directory of the file, which $ORIGIN stands for.
    pub origin: PathBuf,
    // Names that the library expects from elsewhere, and whether it can
    // work without them.
    imported: HashMap<String, bool>,
    symbols: Vec<u8>,
    strings: Vec<u8>,
    versions: Option<Vec<u8>>,
    hash: Option<Vec<u8>>,
    // The section headers, for the alignment of objects.
    headers: Vec<u8>,
    // From the library's version indices to the executable's.
    indices: HashMap<u16, u16>,
}

struct Sections {
    file: File,
    len: u64,
    headers: Vec<u8>,
}

impl Sections {
    fn read(&self, at: u64, size: u64) -> Result<Vec<u8>, String> {
        if at.checked_add(size).is_none_or(|end| end > self.len) {
            return Err("truncated ELF file".into());
        }
        let mut bytes = vec![0; size as usize];
        self.file
            .read_exact_at(&mut bytes, at)
            .map_err(|e| e.to_string())?;
        Ok(bytes)
    }

    fn find(&self, kind: u32) -> Option<&[u8]> {
        self.headers.chunks_exact(64).find(|s| word(s, 4) == kind)
    }

    fn contents(&self, section: &[u8]) -> Result<Vec<u8>, String> {
        self.read(long(section, 24), long(section, 32))
    }

    // What the loader knows about the library by name.
    fn dynamic(&self, library: &mut Library) -> Result<(), String> {
        let section = self.find(SHT_DYNAMIC).ok_or("missing dynamic section")?;
        let strings = self.strings(section)?;
        let mut old = Vec::new();
        for tag in self.contents(section)?.chunks_exact(16) {
            let text = || name(&strings, long(tag, 8) as u32).map(str::to_owned);
            match long(tag, 0) {
                0 => break,
                1 => library.needed.push(text()?),
                14 => library.soname = text()?,
                15 => old.push(text()?), // DT_RPATH
                29 => library.directories.push(text()?),
                _ => {}
            }
        }
        if library.directories.is_empty() {
            library.directories = old;
        }
        Ok(())
    }

    fn strings(&self, section: &[u8]) -> Result<Vec<u8>, String> {
        let strings = self
            .headers
            .chunks_exact(64)
            .nth(word(section, 40) as usize)
            .filter(|s| word(s, 4) == SHT_STRTAB)
            .ok_or("expected an ELF string table")?;
        self.contents(strings)
    }
}

impl Library {
    pub(super) fn open(
        path: &Path,
        soname: Option<&str>,
        name: &str,
        place: usize,
        versions: &mut Vec<Version>,
    ) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        let mut elf = Sections {
            file,
            len,
            headers: Vec::new(),
        };
        let header = elf.read(0, 64)?;
        check_header(&header, 3)?;
        elf.headers = elf.read(long(&header, 40), u64::from(half(&header, 60)) * 64)?;
        let table = elf.find(SHT_DYNSYM).ok_or("missing dynamic symbols")?;
        if long(table, 56) != SYMBOL as u64 || long(table, 32) % SYMBOL as u64 != 0 {
            return Err("invalid ELF table entry size".into());
        }
        let optional = |kind| elf.find(kind).map(|s| elf.contents(s)).transpose();
        let mut library = Self {
            soname: soname.unwrap_or(name).to_owned(),
            needed: Vec::new(),
            directories: Vec::new(),
            origin: path.parent().unwrap_or(Path::new("")).to_owned(),
            imported: HashMap::default(),
            symbols: elf.contents(table)?,
            strings: elf.strings(table)?,
            versions: optional(SHT_GNU_VERSYM)?,
            hash: optional(SHT_GNU_HASH)?,
            headers: Vec::new(),
            indices: HashMap::default(),
        };
        // The libraries that kqcc knows by name only need libc.
        if soname.is_none() {
            elf.dynamic(&mut library)?;
        }
        if let Some(section) = elf.find(SHT_GNU_VERDEF) {
            let (records, strings) = (elf.contents(section)?, elf.strings(section)?);
            library.define_versions(&records, &strings, place, versions)?;
        }
        library.imported = library.imports()?;
        library.headers = elf.headers;
        Ok(library)
    }

    fn define_versions(
        &mut self,
        mut records: &[u8],
        strings: &[u8],
        place: usize,
        versions: &mut Vec<Version>,
    ) -> Result<(), String> {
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
                self.indices.insert(index, versions.len() as u16 + 2);
                versions.push(Version {
                    library: place,
                    name: version.to_owned(),
                    hash: word(def, 8),
                });
            }
            let next = word(def, 16);
            if next == 0 {
                return Ok(());
            }
            records = records
                .get(next as usize..)
                .ok_or("invalid version definition")?;
        }
    }

    // The hash table leaves out undefined symbols and lists them first.
    fn imports(&self) -> Result<HashMap<String, bool>, String> {
        let mut end = self.symbols.len();
        if let Some(hash) = &self.hash {
            let (count, words) = (word(slice(hash, 0, 4)?, 0), word(slice(hash, 8, 4)?, 0));
            let buckets = slice(hash, 16 + u64::from(words) * 8, u64::from(count) * 4)?;
            // Without any definitions, GNU ld does not count the others.
            if buckets.iter().any(|&b| b != 0) {
                end = word(slice(hash, 4, 4)?, 0) as usize * SYMBOL;
            }
        }
        let mut names = HashMap::default();
        for sym in self.symbols[..end.min(self.symbols.len())].chunks_exact(SYMBOL) {
            if matches!(sym[4] >> 4, 1 | 2) && half(sym, 6) == 0 {
                let name = name(&self.strings, word(sym, 0))?;
                names.insert(name.to_owned(), sym[4] >> 4 == 2);
            }
        }
        Ok(names)
    }

    /// The names that the library cannot do without.
    pub(super) fn required(&self) -> impl Iterator<Item = &str> {
        let names = self.imported.iter().filter(|(_, weak)| !**weak);
        names.map(|(name, _)| name.as_str())
    }

    pub(super) fn needs(&self, symbol: &str) -> bool {
        self.imported.get(symbol) == Some(&false)
    }

    pub(super) fn refers(&self, symbol: &str) -> bool {
        self.imported.contains_key(symbol)
    }

    /// Whether the library defines the symbol in any version.
    pub(super) fn defines(&self, symbol: &str) -> Result<bool, String> {
        let defined = self.lookup(symbol, |index| {
            let sym = self.symbol(index)?;
            let found = half(sym, 6) != 0 && name(&self.strings, word(sym, 0))? == symbol;
            Ok(found.then_some(()))
        })?;
        Ok(defined.is_some())
    }

    pub(super) fn find(&self, symbol: &str) -> Result<Option<Export>, String> {
        self.lookup(symbol, |index| self.export(index, symbol))
    }

    fn lookup<T>(
        &self,
        symbol: &str,
        check: impl Fn(usize) -> Result<Option<T>, String>,
    ) -> Result<Option<T>, String> {
        let Some(hash) = &self.hash else {
            for index in 0..self.symbols.len() / SYMBOL {
                if let Some(found) = check(index)? {
                    return Ok(Some(found));
                }
            }
            return Ok(None);
        };
        // The buckets give the first symbol of a chain. The low bit of a
        // stored hash marks the last one.
        let field = |at: usize| slice(hash, at as u64, 4).map(|b| word(b, 0));
        let (count, first) = (field(0)? as usize, field(4)? as usize);
        let words = field(8)? as usize;
        if count == 0 || words == 0 {
            return Ok(None);
        }
        let buckets = 16 + words * 8;
        let chains = buckets + count * 4;
        let wanted = symbol
            .bytes()
            .fold(5381u32, |h, b| h.wrapping_mul(33).wrapping_add(b.into()));
        // Two bits of a filter rule out most names that are not there.
        let bits = long(
            slice(hash, (16 + wanted as usize / 64 % words * 8) as u64, 8)?,
            0,
        );
        let second = wanted.checked_shr(field(12)?).unwrap_or(0);
        if bits >> (wanted % 64) & bits >> (second % 64) & 1 == 0 {
            return Ok(None);
        }
        let mut index = field(buckets + wanted as usize % count * 4)? as usize;
        if index < first {
            return Ok(None);
        }
        loop {
            let found = field(chains + (index - first) * 4)?;
            if found | 1 == wanted | 1 {
                if let Some(result) = check(index)? {
                    return Ok(Some(result));
                }
            }
            if found & 1 != 0 {
                return Ok(None);
            }
            index += 1;
        }
    }

    // An unversioned lookup can bind to a compatibility implementation, so
    // only accept the default version.
    fn export(&self, index: usize, symbol: &str) -> Result<Option<Export>, String> {
        let sym = self.symbol(index)?;
        let visibility = sym[5] & 3;
        if half(sym, 6) == 0
            || !matches!(sym[4] >> 4, 1 | 2)
            || matches!(visibility, 1 | 2)
            || name(&self.strings, word(sym, 0))? != symbol
        {
            return Ok(None);
        }
        let version = match &self.versions {
            Some(table) => match half(slice(table, (index * 2) as u64, 2)?, 0) {
                1 => Some(1),
                // Hidden versions have the high bit set and won't match.
                index => self.indices.get(&index).copied(),
            },
            None => Some(1),
        };
        let object = match sym[4] & 15 {
            1 => Some((half(sym, 6), long(sym, 8))),
            2 | 10 => None,
            _ => return Ok(None),
        };
        Ok(version.map(|version| Export {
            symbol: index,
            object,
            protected: visibility == 3,
            version,
        }))
    }

    fn symbol(&self, index: usize) -> Result<&[u8], String> {
        slice(&self.symbols, index as u64 * SYMBOL as u64, SYMBOL as u64)
    }

    pub(super) fn size(&self, index: usize) -> Result<usize, String> {
        Ok(long(self.symbol(index)?, 16) as usize)
    }

    /// The alignment that an object at the location can have been given.
    pub(super) fn alignment(&self, (section, address): Location) -> u64 {
        let mut headers = self.headers.chunks_exact(64);
        let section = headers.nth(section.into()).map_or(1, |s| long(s, 48));
        section.min(1 << address.trailing_zeros().min(63)).max(1)
    }

    /// The size of what follows a location in its section.
    pub(super) fn room(&self, (section, address): Location) -> u64 {
        let section = self.headers.chunks_exact(64).nth(section.into());
        section.map_or(0, |s| {
            let offset = address.wrapping_sub(long(s, 16));
            long(s, 32).saturating_sub(offset)
        })
    }

    /// The symbols at the location of an object, by index and name.
    pub(super) fn aliases(&self, location: Location) -> Result<Vec<(usize, &str)>, String> {
        let mut found = Vec::new();
        for (index, sym) in self.symbols.chunks_exact(SYMBOL).enumerate() {
            if sym[4] & 15 == 1 && (half(sym, 6), long(sym, 8)) == location {
                found.push((index, name(&self.strings, word(sym, 0))?));
            }
        }
        Ok(found)
    }
}

#[test]
fn finds_the_same_exports_with_and_without_a_hash_table() {
    let dir = std::env::temp_dir().join(format!("kqcc-library-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("lib.c"),
        "int first = 1; extern int again __attribute__((alias(\"first\")));
         int old(void) { return 1; } int new(void) { return 2; }
         __asm__(\".symver old,call@V1\"); __asm__(\".symver new,call@@V2\");
         int outside(void); int (*other)(void) = outside;
         static int hidden(void) { return 3; } int (*use)(void) = hidden;",
    )
    .unwrap();
    std::fs::write(dir.join("map"), "V1 { global: *; }; V2 { } V1;").unwrap();
    for style in ["gnu", "sysv"] {
        let path = dir.join(format!("{style}.so"));
        let status = std::process::Command::new("gcc")
            .current_dir(&dir)
            .args(["-shared", "-fPIC", "-Wl,--version-script=map", "lib.c"])
            .arg("-Wl,-soname,lib.so.4")
            .arg(format!("-Wl,--hash-style={style}"))
            .arg("-o")
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let mut versions = Vec::new();
        let library = Library::open(&path, None, "lib.so", 0, &mut versions).unwrap();
        assert_eq!(library.hash.is_some(), style == "gnu");
        assert_eq!(library.soname, "lib.so.4");
        assert!(library.defines("call").unwrap() && !library.defines("hidden").unwrap());
        assert!(library.needs("outside") && !library.needs("call"));
        let call = library.find("call").unwrap().unwrap();
        assert_eq!(versions[call.version as usize - 2].name, "V2");
        assert!(call.object.is_none());
        let first = library.find("first").unwrap().unwrap();
        assert_eq!(library.size(first.symbol).unwrap(), 4);
        let aliases = library.aliases(first.object.unwrap()).unwrap();
        let mut names = aliases.iter().map(|a| a.1).collect::<Vec<_>>();
        names.sort_unstable();
        assert_eq!(names, ["again", "first"]);
        for missing in ["hidden", "missing", ""] {
            assert!(library.find(missing).unwrap().is_none(), "{missing}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
