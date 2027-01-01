//! Find the file behind -l. Development packages install libNAME.so, which
//! is a library, a link to one or a short linker script naming several.

use super::input;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const SYSTEM: [&str; 9] = [
    "/usr/local/lib/x86_64-linux-gnu",
    "/lib/x86_64-linux-gnu",
    "/usr/lib/x86_64-linux-gnu",
    "/lib64",
    "/usr/lib64",
    "/usr/local/lib64",
    "/usr/local/lib",
    "/lib",
    "/usr/lib",
];

pub enum Found {
    Archive(String),
    Shared {
        path: PathBuf,
        name: String,
        soname: Option<&'static str>,
        as_needed: bool,
    },
}

pub fn directories(first: &[PathBuf]) -> impl Iterator<Item = &Path> {
    first
        .iter()
        .map(PathBuf::as_path)
        .chain(SYSTEM.iter().map(Path::new))
}

// Part of every installation, even without the development files that
// hold the names the linker searches for.
fn runtime(name: &str) -> Option<&'static str> {
    Some(match name {
        "c" => "libc.so.6",
        "m" => "libm.so.6",
        "dl" => "libdl.so.2",
        "z" => "libz.so.1",
        "resolv" => "libresolv.so.2",
        _ => return None,
    })
}

pub fn library(
    name: &str,
    directories: &[PathBuf],
    archive_only: bool,
) -> Result<Vec<Found>, String> {
    find(name, directories, archive_only, 0)
}

fn find(
    name: &str,
    first: &[PathBuf],
    archive_only: bool,
    depth: usize,
) -> Result<Vec<Found>, String> {
    let names = if let Some(file) = name.strip_prefix(':') {
        vec![file.to_owned()]
    } else if archive_only {
        vec![format!("lib{name}.a")]
    } else {
        vec![format!("lib{name}.so"), format!("lib{name}.a")]
    };
    // A shared library and an archive in one directory: the former wins.
    // A directory from -L comes before every later directory.
    let search = |dirs: &mut dyn Iterator<Item = &Path>| {
        dirs.flat_map(|dir| names.iter().map(move |name| dir.join(name)))
            .find(|path| path.is_file())
    };
    let path = match search(&mut first.iter().map(PathBuf::as_path)) {
        Some(path) => path,
        None => {
            if let Some(soname) = runtime(name).filter(|_| !archive_only) {
                if let Some(path) = system_library(soname) {
                    return Ok(vec![Found::Shared {
                        path,
                        name: soname.to_owned(),
                        soname: Some(soname),
                        as_needed: false,
                    }]);
                }
            }
            search(&mut SYSTEM.iter().map(Path::new))
                .ok_or_else(|| format!("cannot find library '-l{name}'"))?
        }
    };
    // The loader has its own search path, so it only gets the filename.
    let file = path.file_name().unwrap_or_default();
    let file = file.to_string_lossy().into_owned();
    let mut found = open(path, first, archive_only, depth)?;
    if let [Found::Shared { name, .. }] = found.as_mut_slice() {
        if name.ends_with(&file) {
            *name = file;
        }
    }
    Ok(found)
}

/// A library given by its path.
pub fn file(path: &str) -> Result<Found, String> {
    let mut found = open(path.into(), &[], false, 0)?;
    match found.pop() {
        Some(file) if found.is_empty() => Ok(file),
        _ => Err(format!("'{path}' is not a shared library")),
    }
}

/// A library that another one needs, looked up as the loader does it. Each
/// list of directories comes with what $ORIGIN stands for in it.
pub fn needed<T>(
    name: &str,
    lists: &[(&[String], &Path)],
    open: impl Fn(&Path) -> Option<T>,
) -> Option<T> {
    let open = |path: PathBuf| path.is_file().then(|| open(&path)).flatten();
    if name.contains('/') {
        return open(name.into());
    }
    let listed = lists.iter().flat_map(|(list, origin)| {
        let dirs = list.iter().flat_map(|dirs| dirs.split(':'));
        dirs.filter(|dir| !dir.is_empty()).map(move |dir| {
            let rest = dir.strip_prefix("$ORIGIN");
            match rest.or_else(|| dir.strip_prefix("${ORIGIN}")) {
                Some(rest) => origin.join(rest.trim_start_matches('/')),
                None => PathBuf::from(dir),
            }
        })
    });
    listed
        .chain(SYSTEM.iter().map(PathBuf::from))
        .find_map(|dir| open(dir.join(name)))
}

pub fn system_library(soname: &str) -> Option<PathBuf> {
    SYSTEM
        .iter()
        .map(|dir| Path::new(dir).join(soname))
        .find(|path| path.is_file())
}

fn open(
    path: PathBuf,
    first: &[PathBuf],
    archive_only: bool,
    depth: usize,
) -> Result<Vec<Found>, String> {
    let error = |e: String| format!("{}: {e}", path.display());
    let mut start = [0; 20];
    let mut file = fs::File::open(&path).map_err(|e| error(e.to_string()))?;
    let count = file.read(&mut start).map_err(|e| error(e.to_string()))?;
    if start.starts_with(b"!<") {
        // Inputs are told apart by name.
        if path.extension().is_none_or(|end| end != "a") {
            return Err(error("the name of an archive must end in '.a'".into()));
        }
        let path = path.into_os_string().into_string();
        return Ok(vec![Found::Archive(path.map_err(|_| "invalid path")?)]);
    }
    if start.starts_with(b"\x7fELF") {
        if count < start.len() || input::half(&start, 16) != 3 {
            return Err(error("expected a shared library".into()));
        }
        return Ok(vec![Found::Shared {
            name: path.display().to_string(),
            path,
            soname: None,
            as_needed: false,
        }]);
    }
    if depth == 8 {
        return Err(error("linker scripts nest too deeply".into()));
    }
    let text = fs::read_to_string(&path).map_err(|e| error(e.to_string()))?;
    let mut all = Vec::new();
    for (name, as_needed) in script(&text).ok_or_else(|| error("unsupported library".into()))? {
        let mut found = if let Some(name) = name.strip_prefix("-l") {
            find(name, first, archive_only, depth + 1)?
        } else {
            // A plain name can also be next to the script.
            let beside = path.parent().unwrap_or(Path::new("")).join(name);
            let target = directories(first)
                .map(|dir| dir.join(name))
                .find(|path| path.is_file())
                .filter(|_| !beside.is_file())
                .unwrap_or(beside);
            open(target, first, archive_only, depth + 1)?
        };
        for file in &mut found {
            if let Found::Shared { as_needed: a, .. } = file {
                *a |= as_needed;
            }
        }
        all.append(&mut found);
    }
    Ok(all)
}

// Only the commands that stand for other files: GROUP, INPUT, AS_NEEDED.
fn script(text: &str) -> Option<Vec<(&str, bool)>> {
    let mut words = Vec::new();
    let mut rest = text;
    loop {
        rest = rest.trim_start();
        if let Some(comment) = rest.strip_prefix("/*") {
            rest = comment.split_once("*/")?.1;
            continue;
        }
        let first = rest.chars().next();
        let len = match first {
            None => break,
            Some('(' | ')' | ',') => 1,
            Some(_) => rest
                .find(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ','))
                .unwrap_or(rest.len()),
        };
        let (word, tail) = rest.split_at(len);
        words.push(word);
        rest = tail;
    }
    let mut files = Vec::new();
    let mut words = words.into_iter().filter(|word| *word != ",");
    while let Some(command) = words.next() {
        if words.next() != Some("(") {
            return None;
        }
        let keep = match command {
            "OUTPUT_FORMAT" => false,
            "GROUP" | "INPUT" => true,
            _ => return None,
        };
        let mut as_needed = false;
        loop {
            match words.next()? {
                ")" if as_needed => as_needed = false,
                ")" => break,
                "AS_NEEDED" if keep && !as_needed => {
                    as_needed = true;
                    if words.next() != Some("(") {
                        return None;
                    }
                }
                "(" => return None,
                name if keep => files.push((name, as_needed)),
                _ => {}
            }
        }
    }
    Some(files)
}

#[test]
fn reads_library_scripts() {
    let text = "/* GNU ld script */\nOUTPUT_FORMAT(elf64-x86-64)
        GROUP ( /lib/libm.so.6 AS_NEEDED ( /lib/libmvec.so.1 ) )\nINPUT(-ltinfo, libx.a)";
    let expected = [
        ("/lib/libm.so.6", false),
        ("/lib/libmvec.so.1", true),
        ("-ltinfo", false),
        ("libx.a", false),
    ];
    assert_eq!(script(text).unwrap(), expected);
    for bad in [
        "SECTIONS { }",
        "GROUP ( a",
        "GROUP a",
        "/* open",
        "GROUP((a))",
    ] {
        assert!(script(bad).is_none(), "{bad}");
    }
}
