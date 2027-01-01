//! Parse the command line. kqcc has one driver for everything, so options
//! for gcc, its preprocessor and its linker all end up here. An option that
//! would change the result in a way kqcc does not implement is an error.

mod gcc;

use crate::cache::usage;
use crate::hash::HashSet;
use crate::linker::{self, Shared, search};
use crate::{dependencies, diag, preprocess};
use std::fs;
use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::thread;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Executable,
    Object,
    Preprocess,
    /// Write Make rules in place of the preprocessed text.
    Dependencies,
}

pub struct Options {
    pub inputs: Vec<String>,
    pub jobs: usize,
    pub link: linker::Options,
    pub map: Option<PathBuf>,
    /// Do not print warnings. The cache still records them.
    pub stats: bool,
    pub ripple: bool,
    pub verify_objects: bool,
    pub incremental: Option<PathBuf>,
    pub cache_limit: Option<u64>,
    pub cache_task: Option<CacheTask>,
    pub output: Option<PathBuf>,
    pub mode: Mode,
    pub pp: preprocess::Options,
    pub deps: dependencies::Dependencies,
}

impl Options {
    /// Whether each source becomes an object, which the linker may read later.
    pub fn objects(&self) -> bool {
        self.mode == Mode::Object
            || self.inputs.len() > 1
            || self.link.needs_objects()
            || self.map.is_some()
    }
}

pub enum CacheTask {
    Report(PathBuf),
    Clean(PathBuf),
}

pub fn object_path(input: &str) -> Result<PathBuf, String> {
    let name = Path::new(input)
        .file_name()
        .ok_or("invalid input filename")?;
    Ok(Path::new(name).with_extension("o"))
}

pub fn link_input(path: &str) -> bool {
    path.ends_with(".o") || path.ends_with(".a")
}

pub fn assembly_input(path: &str) -> bool {
    path.ends_with(".S")
}

// libz.so or libz.so.1.3
fn shared_library(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.split_once(".so").is_some_and(|(_, version)| {
        version.is_empty()
            || version.starts_with('.') && version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    })
}

/// What the command line lists for the linker, in order. Libraries are
/// looked up at the end because -L also applies to an earlier -l.
struct Item {
    name: String,
    library: bool,
    archive_only: bool,
    as_needed: bool,
}

#[derive(Default)]
struct Parser {
    items: Vec<Item>,
    sources: usize,
    // After -x c, a file is C source whatever its name.
    language: bool,
    untyped_stdin: bool,
    jobs: Option<usize>,
    directories: Vec<PathBuf>,
    archive_only: bool,
    as_needed: bool,
    group: Option<usize>,
    groups: Vec<Range<usize>>,
    whole: Option<usize>,
    whole_archives: Vec<Range<usize>>,
    // A linker option that takes the next linker argument as its value.
    waiting: Option<String>,
    no_startup: bool,
    link: linker::Options,
    map: Option<PathBuf>,
    stats: bool,
    ripple: bool,
    verify_objects: bool,
    incremental: Option<PathBuf>,
    cache_limit: Option<u64>,
    cache_task: Option<CacheTask>,
    output: Option<PathBuf>,
    mode: Option<Mode>,
    // Errors that a later opposite option can withdraw.
    rejected: Vec<(&'static str, String)>,
    standard: Option<&'static gcc::Standard>,
    pthread: bool,
    verbose: bool,
    pp: preprocess::Options,
    deps: dependencies::Dependencies,
}

type Args = std::vec::IntoIter<String>;

/// Options that answer a question end the build: return no options for them.
pub fn parse(args: Vec<String>) -> Result<Option<Options>, String> {
    let mut args = gcc::response_files(args)?.into_iter();
    let mut parser = Parser::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{}", crate::USAGE);
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("kqcc {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            _ => {}
        }
        if let Some(answer) = gcc::query(&arg, &parser.directories) {
            println!("{answer}");
            return Ok(None);
        }
        parser.option(arg, &mut args)?;
    }
    if parser.verbose {
        eprintln!(
            "kqcc version {}\nTarget: {}",
            env!("CARGO_PKG_VERSION"),
            gcc::TARGET
        );
        if parser.items.is_empty() {
            return Ok(None);
        }
    }
    parser.finish().map(Some)
}

fn value(flag: &str, args: &mut Args) -> Result<String, String> {
    args.next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing argument after '{flag}'"))
}

// Take the value from the same argument, as in -Iinclude, or the next one.
fn joined(arg: &str, flag: &str, args: &mut Args) -> Result<String, String> {
    match &arg[flag.len()..] {
        "" => args
            .next()
            .ok_or_else(|| format!("missing argument after '{flag}'")),
        rest => Ok(rest.to_owned()),
    }
}

impl Parser {
    fn option(&mut self, arg: String, args: &mut Args) -> Result<(), String> {
        match arg.as_str() {
            "-E" => self.mode(Mode::Preprocess)?,
            "-c" => self.mode(Mode::Object)?,
            "-M" | "-MM" => {
                self.mode(Mode::Dependencies)?;
                self.pp.system_dependencies |= arg == "-M";
            }
            "-MD" | "-MMD" => {
                self.deps.enabled = true;
                self.pp.system_dependencies |= arg == "-MD";
            }
            "-MP" => self.deps.phony = true,
            "-pthread" => self.pthread = true,
            "-w" => drop(self.pp.warnings.option(&arg)?),
            "-v" => self.verbose = true,
            "-P" | "-pipe" => {}
            "-r" => self.link.relocatable = true,
            "-s" => self.link.strip = true,
            "-rdynamic" => self.link.export_dynamic = true,
            "-nostdlib" | "-nostartfiles" => self.no_startup = true,
            "-nostdinc" => self.pp.no_standard_includes = true,
            "-include" | "-isystem" | "-iquote" | "-idirafter" => {
                let value = value(&arg, args)?;
                self.include(&arg, value)?;
            }
            "-Xlinker" => {
                let value = value(&arg, args)?;
                self.linker(&value)?;
            }
            "--param" => drop(value(&arg, args)?),
            "--start-group" | "--end-group" => self.linker(&arg)?,
            "--ripple" => self.ripple = true,
            "--verify-objects" => self.verify_objects = true,
            "--stats" => self.stats = true,
            "--incremental" => {
                let dir = args
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or("missing directory after '--incremental'")?;
                self.incremental = Some(PathBuf::from(dir));
            }
            "--cache-limit" => {
                let limit = usage::size(&args.next().unwrap_or_default());
                self.cache_limit =
                    Some(limit.ok_or("'--cache-limit' requires a size such as 500M or 2G")?);
            }
            "--cache-report" | "--cache-clean" => {
                let dir = args.next().filter(|s| !s.is_empty()).map(PathBuf::from);
                let dir = dir.ok_or_else(|| format!("missing directory after '{arg}'"))?;
                let task = if arg == "--cache-clean" {
                    CacheTask::Clean(dir)
                } else {
                    CacheTask::Report(dir)
                };
                if self.cache_task.replace(task).is_some() {
                    return Err("only one cache command is allowed".into());
                }
            }
            "-u" => {
                let symbol = value(&arg, args)?;
                self.link.undefined.push(symbol);
            }
            "-" => self.input(arg)?,
            _ if !arg.starts_with('-') => self.input(arg)?,
            _ => return self.prefixed(arg, args),
        }
        Ok(())
    }

    // Options that start with a name. Returns false if none matches.
    fn named(&mut self, arg: &str) -> Result<bool, String> {
        let error =
            gcc::unsupported(arg).map(|reason| format!("unsupported option '{arg}': {reason}"));
        if let Some(setting) = gcc::setting(arg) {
            self.rejected.retain(|(other, _)| *other != setting);
            self.rejected.extend(error.map(|error| (setting, error)));
            return Ok(true);
        }
        if let Some(error) = error {
            return Err(error);
        }
        if arg.starts_with("-g") {
            self.pp.debug = gcc::debug(arg)?;
        } else if let Some(list) = arg.strip_prefix("-Wl,") {
            list.split(',').try_for_each(|arg| self.linker(arg))?;
        } else if let Some(list) = arg.strip_prefix("-Wp,") {
            self.preprocessor(list)?;
        } else if let Some(name) = arg.strip_prefix("-std=") {
            self.standard = Some(gcc::standard(name)?);
        } else if !self.pp.warnings.option(arg)? && !diag::option(arg)? && !gcc::no_effect(arg) {
            let flags = ["-isystem", "-iquote", "-idirafter", "-include"];
            let mut values = flags.iter().map(|flag| (flag, arg.strip_prefix(flag)));
            let Some((flag, value)) = values.find_map(|(flag, v)| Some((flag, v?))) else {
                return Ok(false);
            };
            self.include(flag, value.to_owned())?;
        }
        Ok(true)
    }

    fn prefixed(&mut self, arg: String, args: &mut Args) -> Result<(), String> {
        // Builds pass many of these, and no longer name starts like them.
        let short = matches!(
            arg.as_bytes()[1],
            b'j' | b'I' | b'D' | b'U' | b'o' | b'l' | b'L' | b'x' | b'T'
        );
        if !short && self.named(&arg)? {
            return Ok(());
        }
        let Some(flag) = arg.get(..2) else {
            return Err(format!("unknown option '{arg}'"));
        };
        if let Some(flag) = arg.get(..3).filter(|f| matches!(*f, "-MF" | "-MT" | "-MQ")) {
            let value = joined(&arg, flag, args)?;
            if value.is_empty() {
                return Err(format!("missing argument after '{flag}'"));
            }
            return self.dependency(flag, &value);
        }
        if !short {
            return Err(format!("unknown option '{arg}'"));
        }
        let value = joined(&arg, flag, args)?;
        match flag {
            "-j" => {
                self.jobs = Some(
                    value
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("'-j' requires a positive integer")?,
                );
            }
            "-o" => self.output = Some(PathBuf::from(value)),
            // Like gcc, keep the installed headers in their usual place.
            "-I" if preprocess::installed_directory(Path::new(&value)) => {}
            "-I" => self.pp.includes.push(PathBuf::from(value)),
            "-l" => self.library(value)?,
            "-L" => self.directories.push(PathBuf::from(value)),
            "-x" => match value.as_str() {
                "c" => self.language = true,
                "none" => self.language = false,
                _ => return Err(format!("language '{value}' is unsupported")),
            },
            "-T" => return Err("linker scripts are unsupported".into()),
            _ => self.pp.definitions.push((flag == "-D", value)),
        }
        Ok(())
    }

    fn mode(&mut self, next: Mode) -> Result<(), String> {
        // -M reads the sources and writes nothing else.
        self.mode = Some(match (self.mode, next) {
            (Some(Mode::Dependencies), _) | (_, Mode::Dependencies) => Mode::Dependencies,
            (Some(mode), _) if mode != next => return Err("cannot combine '-c' and '-E'".into()),
            _ => next,
        });
        Ok(())
    }

    fn input(&mut self, name: String) -> Result<(), String> {
        let linked = link_input(&name) || shared_library(&name);
        if self.language && (linked || assembly_input(&name)) {
            return Err(format!("'{name}' after '-x c' is unsupported"));
        }
        if !linked {
            self.sources += 1;
            if !self.language {
                if let Some(language) = gcc::other_language(&name) {
                    return Err(format!("'{name}': {language} is unsupported"));
                }
                self.untyped_stdin |= name == "-";
            }
        }
        self.item(name, false);
        Ok(())
    }

    fn library(&mut self, name: String) -> Result<(), String> {
        if name.is_empty() {
            return Err("missing library name after '-l'".into());
        }
        self.item(name, true);
        Ok(())
    }

    fn item(&mut self, name: String, library: bool) {
        self.items.push(Item {
            library,
            archive_only: self.archive_only,
            as_needed: self.as_needed,
            name,
        });
    }

    fn include(&mut self, flag: &str, value: String) -> Result<(), String> {
        let list = match flag {
            "-include" => {
                if value.is_empty() || value.contains(['"', '\n', '\\']) {
                    return Err(format!("unsupported header name '{value}'"));
                }
                self.pp.forced.push(value);
                return Ok(());
            }
            "-isystem" => &mut self.pp.system,
            "-iquote" => &mut self.pp.quoted,
            _ => &mut self.pp.after,
        };
        list.push(PathBuf::from(value));
        Ok(())
    }

    fn dependency(&mut self, flag: &str, value: &str) -> Result<(), String> {
        if flag != "-MF" {
            return self.deps.target(value, flag == "-MQ");
        }
        if value == "-" {
            return Err("writing dependencies to stdout is unsupported".into());
        }
        self.deps.file = Some(PathBuf::from(value));
        Ok(())
    }

    // The preprocessor's own -MD and -MMD take the output file as a value.
    fn preprocessor(&mut self, list: &str) -> Result<(), String> {
        let mut args = list.split(',').map(str::to_owned).collect::<Vec<_>>();
        if let [flag, file] = args.as_slice() {
            if matches!(flag.as_str(), "-MD" | "-MMD") {
                self.deps.enabled = true;
                self.pp.system_dependencies |= flag == "-MD";
                return self.dependency("-MF", file);
            }
        }
        let allowed = |arg: &str| {
            ["-D", "-U", "-I", "-MT", "-MQ", "-MF", "-MP", "-P", "-w"]
                .iter()
                .any(|flag| arg.starts_with(flag))
        };
        if !args.first().is_some_and(|arg| allowed(arg)) {
            return Err(format!("unknown option '-Wp,{list}'"));
        }
        let first = args.remove(0);
        let mut args = args.into_iter();
        self.option(first, &mut args)?;
        match args.next() {
            Some(_) => Err(format!("unknown option '-Wp,{list}'")),
            None => Ok(()),
        }
    }

    fn linker(&mut self, arg: &str) -> Result<(), String> {
        let unknown = || Err(format!("unknown linker option '{arg}'"));
        if let Some(option) = self.waiting.take() {
            return self.linker_value(&option, arg);
        }
        let Some(name) = arg.strip_prefix('-') else {
            return self.input(arg.to_owned());
        };
        // ld accepts one or two dashes for every long option.
        let name = name.strip_prefix('-').unwrap_or(name);
        if let Some((option, value)) = name.split_once('=') {
            return self.linker_value(option, value);
        }
        match name {
            "start-group" | "(" => {
                if self.group.replace(self.items.len()).is_some() {
                    return Err("nested archive group".into());
                }
            }
            "end-group" | ")" => {
                let start = self.group.take().ok_or("unmatched --end-group")?;
                self.groups.push(start..self.items.len());
            }
            "whole-archive" => {
                self.whole.get_or_insert(self.items.len());
            }
            "no-whole-archive" => {
                if let Some(start) = self.whole.take() {
                    self.whole_archives.push(start..self.items.len());
                }
            }
            "as-needed" => self.as_needed = true,
            "no-as-needed" => self.as_needed = false,
            "Bstatic" | "dn" | "non_shared" => self.archive_only = true,
            "Bdynamic" | "dy" | "call_shared" => self.archive_only = false,
            "E" | "export-dynamic" => self.link.export_dynamic = true,
            "no-export-dynamic" => self.link.export_dynamic = false,
            "allow-multiple-definition" => self.link.multiple_definitions = true,
            "enable-new-dtags" => self.link.old_rpath = false,
            "disable-new-dtags" => self.link.old_rpath = true,
            "rpath" | "rpath-link" | "R" | "z" | "Map" | "u" | "undefined" | "sort-section"
            | "hash-style" | "m" | "L" | "l" => self.waiting = Some(name.to_owned()),
            // An executable without debugging information has no symbols.
            "s" | "strip-all" | "S" | "strip-debug" => self.link.strip = true,
            // Unresolved references are an error in any case, and removing
            // unused sections only saves space.
            "x"
            | "discard-all"
            | "X"
            | "discard-locals"
            | "no-undefined"
            | "gc-sections"
            | "no-gc-sections"
            | "sort-common"
            | "warn-common"
            | "fatal-warnings"
            | "no-fatal-warnings"
            | "verbose"
            | "no-copy-dt-needed-entries"
            | "O0"
            | "O1"
            | "O2"
            | "no-pie" => {}
            _ => match name.split_at_checked(1) {
                Some((option @ ("L" | "l" | "z" | "u" | "R"), value)) => {
                    return self.linker_value(option, value);
                }
                _ => return unknown(),
            },
        }
        Ok(())
    }

    fn linker_value(&mut self, option: &str, value: &str) -> Result<(), String> {
        if value.is_empty() {
            return Err(format!("missing value for linker option '{option}'"));
        }
        match (option, value) {
            ("rpath" | "R", _) => self.link.rpath.push(value.to_owned()),
            ("rpath-link", _) => self.link.rpath_link.push(value.to_owned()),
            ("Map", _) => self.map = Some(PathBuf::from(value)),
            ("u" | "undefined", _) => self.link.undefined.push(value.to_owned()),
            ("L" | "library-path", _) => self.directories.push(PathBuf::from(value)),
            ("l" | "library", _) => self.library(value.to_owned())?,
            // The dynamic section asks for immediate binding already, and
            // the stack is never executable.
            ("z", "now" | "noexecstack" | "defs" | "norelro" | "combreloc") => {}
            ("z", "muldefs") => self.link.multiple_definitions = true,
            ("sort-section", "alignment" | "name" | "none") => {}
            ("sort-common", "ascending" | "descending") => {}
            ("hash-style", "sysv" | "gnu" | "both") => {}
            ("build-id", "none") | ("m", "elf_x86_64") => {}
            _ => return Err(format!("unknown linker option '{option}={value}'")),
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Options, String> {
        if let Some((_, error)) = self.rejected.pop() {
            return Err(error);
        }
        if let Some(option) = &self.waiting {
            return Err(format!("missing value for linker option '{option}'"));
        }
        if self.group.is_some() {
            return Err("missing --end-group".into());
        }
        if let Some(start) = self.whole.take() {
            self.whole_archives.push(start..self.items.len());
        }
        let mode = self.mode.unwrap_or(Mode::Executable);
        if self.cache_task.is_some() {
            if !self.items.is_empty() || self.incremental.is_some() {
                return Err("cache commands cannot be combined with a build".into());
            }
        } else if self.cache_limit.is_some() && self.incremental.is_none() {
            return Err("'--cache-limit' requires '--incremental'".into());
        } else if self.items.iter().all(|item| item.library) {
            return Err("no input file".into());
        }
        if self.untyped_stdin && !matches!(mode, Mode::Preprocess | Mode::Dependencies) {
            return Err("reading C from '-' requires '-E' or '-x c'".into());
        }
        let inputs = if mode == Mode::Executable {
            self.link_inputs()?
        } else {
            self.source_inputs(mode)?
        };
        if self.ripple
            && (self.incremental.is_none() || matches!(mode, Mode::Preprocess | Mode::Dependencies))
        {
            return Err("--ripple requires --incremental and compilation".into());
        }
        // Sources that go straight into a stripped program need no lines.
        self.pp.debug &= mode != Mode::Executable || self.link.relocatable || !self.link.strip;
        if self.ripple && self.pp.debug {
            return Err("--ripple traces function reuse, which '-g' turns off".into());
        }
        if self.pthread {
            self.pp.definitions.insert(0, (true, "_REENTRANT=1".into()));
        }
        if let Some(standard) = self.standard {
            standard.apply(&mut self.pp);
        }
        // gcc ignores -I for a directory that is also a system directory,
        // even under another name.
        if !self.pp.system.is_empty() || !self.pp.after.is_empty() {
            let identity = |dir: &PathBuf| {
                let info = fs::metadata(dir).ok()?;
                Some((info.dev(), info.ino()))
            };
            let system = self.pp.system.iter().chain(&self.pp.after);
            let system = system.filter_map(identity).collect::<Vec<_>>();
            self.pp
                .includes
                .retain(|dir| identity(dir).is_none_or(|id| !system.contains(&id)));
        }
        if mode == Mode::Dependencies {
            self.pp.dependencies = Some(Default::default());
        } else if self.deps.enabled {
            if mode != Mode::Object {
                return Err("'-MD' and '-MMD' require '-c'".into());
            }
            if inputs.len() != 1 && self.deps.needs_one_source() {
                return Err("dependency options require '-c' with one source file".into());
            }
            self.pp.dependencies = Some(Default::default());
        } else if self.deps.has_options() {
            return Err("dependency options require '-MMD'".into());
        }
        if inputs.iter().filter(|s| !link_input(s)).count() > 1 {
            self.pp.cache = Some(preprocess::Cache::default());
        }
        let jobs = self.jobs.unwrap_or_else(|| {
            if inputs.len() == 1 {
                1
            } else {
                thread::available_parallelism().map_or(1, usize::from)
            }
        });
        Ok(Options {
            inputs,
            jobs,
            link: self.link,
            map: self.map,
            stats: self.stats,
            ripple: self.ripple,
            verify_objects: self.verify_objects,
            incremental: self.incremental,
            cache_limit: self.cache_limit,
            cache_task: self.cache_task,
            output: self.output,
            mode,
            pp: self.pp,
            deps: self.deps,
        })
    }

    // Libraries and linker options have no effect here, as with gcc. An
    // object file would silently not be used.
    fn source_inputs(&mut self, mode: Mode) -> Result<Vec<String>, String> {
        let inputs = self
            .items
            .drain(..)
            .filter(|item| !item.library)
            .map(|item| item.name)
            .collect::<Vec<_>>();
        if self.sources != inputs.len() || self.link.relocatable {
            return Err("object files, archives and '-r' require linking".into());
        }
        if inputs.len() > 1 && self.output.is_some() && mode != Mode::Dependencies {
            return Err("cannot use '-o' with multiple inputs and '-c' or '-E'".into());
        }
        if mode == Mode::Object && self.output.is_none() {
            let mut paths = HashSet::default();
            for input in &inputs {
                let path = object_path(input)?;
                if !paths.insert(path.clone()) {
                    return Err(format!("multiple inputs write '{}'", path.display()));
                }
            }
        }
        Ok(inputs)
    }

    fn link_inputs(&mut self) -> Result<Vec<String>, String> {
        let relocatable = self.link.relocatable;
        if self.no_startup && !relocatable {
            return Err("'-nostdlib' is only supported with '-r'".into());
        }
        let mut inputs = Vec::new();
        // Where the files of each item start in the final lists.
        let mut starts = Vec::with_capacity(self.items.len() + 1);
        for item in &self.items {
            starts.push((inputs.len(), self.link.libraries.len()));
            let found = if item.library {
                search::library(&item.name, &self.directories, item.archive_only)?
            } else if shared_library(&item.name) {
                vec![search::file(&item.name)?]
            } else {
                inputs.push(item.name.clone());
                continue;
            };
            for file in found {
                match file {
                    search::Found::Archive(path) => inputs.push(path),
                    search::Found::Shared {
                        path,
                        name,
                        soname,
                        as_needed,
                    } => self.link.libraries.push(Shared {
                        path,
                        name,
                        soname,
                        as_needed: as_needed || item.as_needed,
                        position: inputs.len(),
                    }),
                }
            }
        }
        starts.push((inputs.len(), self.link.libraries.len()));
        let place = |ranges: &[Range<usize>]| {
            ranges
                .iter()
                .map(|range| {
                    (
                        starts[range.start].0..starts[range.end].0,
                        starts[range.end].1,
                    )
                })
                .filter(|(range, _)| !range.is_empty())
                .collect::<Vec<_>>()
        };
        let group = |(inputs, libraries)| linker::Group { inputs, libraries };
        let output = self.output.as_deref().and_then(Path::parent);
        self.link.origin = output.unwrap_or(Path::new("")).to_owned();
        self.link.groups = place(&self.groups).into_iter().map(group).collect();
        let whole = place(&self.whole_archives).into_iter();
        self.link.whole_archives = whole.map(|(range, _)| range).collect();
        if relocatable {
            if !self.link.libraries.is_empty() || inputs.iter().any(|path| path.ends_with(".a")) {
                return Err("'-r' only combines object files".into());
            }
            if self.output.is_none() {
                return Err("'-r' requires '-o'".into());
            }
        }
        Ok(inputs)
    }
}
