//! Look up symbols in a shared library. libc takes megabytes, but its
//! symbol tables are small, so read only those.
use super::input::{SHT_STRTAB, check_header, half, long, name, slice, word};
use std::collections::HashMap;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;

const SHT_DYNSYM: u32 = 11;
const SHT_GNU_HASH: u32 = 0x6fff_fff6;
const SHT_GNU_VERDEF: u32 = 0x6fff_fffd;
const SHT_GNU_VERSYM: u32 = 0x6fff_ffff;
const SYMBOL: usize = 24;

pub(super) struct Version {
    pub library: &'static str,
    pub name: String,
    pub hash: u32,
}

/// Where a library keeps an object. Aliases share the location.
pub(super) type Location = (u16, u64);

pub(super) struct Export {
    pub symbol: usize,
    pub object: Option<Location>,
    pub version: u16,
}

pub(super) struct Library {
    pub soname: &'static str,
    symbols: Vec<u8>,
    strings: Vec<u8>,
    versions: Option<Vec<u8>>,
    hash: Option<Vec<u8>>,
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
        soname: &'static str,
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
            soname,
            symbols: elf.contents(table)?,
            strings: elf.strings(table)?,
            versions: optional(SHT_GNU_VERSYM)?,
            hash: optional(SHT_GNU_HASH)?,
            indices: HashMap::new(),
        };
        if let Some(section) = elf.find(SHT_GNU_VERDEF) {
            library.define_versions(&elf.contents(section)?, &elf.strings(section)?, versions)?;
        }
        Ok(library)
    }

    fn define_versions(
        &mut self,
        mut records: &[u8],
        strings: &[u8],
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
                    library: self.soname,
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

    pub(super) fn find(&self, symbol: &str) -> Result<Option<Export>, String> {
        let Some(hash) = &self.hash else {
            for index in 0..self.symbols.len() / SYMBOL {
                if let Some(export) = self.export(index, symbol)? {
                    return Ok(Some(export));
                }
            }
            return Ok(None);
        };
        // The buckets give the first symbol of a chain. The low bit of a
        // stored hash marks the last one.
        let field = |at: usize| slice(hash, at as u64, 4).map(|b| word(b, 0));
        let (count, first) = (field(0)? as usize, field(4)? as usize);
        if count == 0 {
            return Ok(None);
        }
        let buckets = 16 + field(8)? as usize * 8;
        let chains = buckets + count * 4;
        let wanted = symbol
            .bytes()
            .fold(5381u32, |h, b| h.wrapping_mul(33).wrapping_add(b.into()));
        let mut index = field(buckets + wanted as usize % count * 4)? as usize;
        if index < first {
            return Ok(None);
        }
        loop {
            let found = field(chains + (index - first) * 4)?;
            if found | 1 == wanted | 1 {
                if let Some(export) = self.export(index, symbol)? {
                    return Ok(Some(export));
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
        if half(sym, 6) == 0
            || !matches!(sym[4] >> 4, 1 | 2)
            || sym[5] & 3 != 0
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
            version,
        }))
    }

    fn symbol(&self, index: usize) -> Result<&[u8], String> {
        slice(&self.symbols, index as u64 * SYMBOL as u64, SYMBOL as u64)
    }

    pub(super) fn size(&self, index: usize) -> Result<usize, String> {
        Ok(long(self.symbol(index)?, 16) as usize)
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
         static int hidden(void) { return 3; } int (*use)(void) = hidden;",
    )
    .unwrap();
    std::fs::write(dir.join("map"), "V1 { global: *; }; V2 { } V1;").unwrap();
    for style in ["gnu", "sysv"] {
        let path = dir.join(format!("{style}.so"));
        let status = std::process::Command::new("gcc")
            .current_dir(&dir)
            .args(["-shared", "-fPIC", "-Wl,--version-script=map", "lib.c"])
            .arg(format!("-Wl,--hash-style={style}"))
            .arg("-o")
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let mut versions = Vec::new();
        let library = Library::open(&path, "lib.so", &mut versions).unwrap();
        assert_eq!(library.hash.is_some(), style == "gnu");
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
