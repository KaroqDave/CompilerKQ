//! kqcc: a small, fast C compiler for x86-64 Linux.

mod alloc;
mod ast;
mod cache;
mod codegen;
mod dependencies;
mod diag;
mod dwarf;
mod elf;
mod extended;
mod hash;
mod lexer;
mod linker;
mod linux;
mod object;
mod options;
mod parser;
mod preprocess;
mod ripple;
mod scan;
mod stats;
mod types;
mod warnings;

use crate::hash::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use cache::usage;
use codegen::{Cache, Codegen};
use diag::Error;
use options::{CacheTask, Mode, Options, assembly_input, link_input, object_path};
use parser::{Parser, TranslationUnit};
use preprocess::Validation;
use stats::Metric;

const USAGE: &str = "\
usage: kqcc [options] <file.c|file.o|file.a|file.so> ...

options:
  -o <output>    write to <output> (default: a.out, <file>.o or stdout)
  -E             preprocess only
  -c             write a relocatable ELF object without linking
  -r             combine objects into one without resolving symbols
  -O<level>      accepted, but kqcc does not optimise
  -std=<name>    c99, c11 (default), c17, gnu99, gnu11 or gnu17
  -g             write DWARF 5 line information (-g0 turns it off)
  -x c           treat the following inputs as C, including - for stdin
  -pthread       define _REENTRANT for glibc thread support
  -MMD, -MD      also write Make dependencies for each -c input (-MMD omits
                 system headers)
  -MM, -M        only write Make dependencies, to stdout or a file
  -MF <path>     choose the dependency file (default: object path with .d)
  -MT <target>   set a Make target (-MQ quotes special characters)
  -MP            add empty rules for header dependencies
  -j <jobs>      maximum concurrent compilations (default: available CPUs)
  -l <name>      link lib<name>.so or lib<name>.a
  -L <dir>       search <dir> for libraries first
  -rdynamic      export the program's symbols to shared libraries
  -Wl,<option>   pass a linker option, such as -rpath,<dir> or --as-needed
  --start-group, --end-group  search enclosed archives until resolved
  -I <dir>       search <dir> before system headers
  -iquote <dir>, -isystem <dir>, -idirafter <dir>  search for quoted names
                 only, before or after the installed headers
  -nostdinc      do not search the installed headers
  -include <file>  include <file> before each source
  -D <name>[=value]  define a macro (default value: 1)
  -U <name>      undefine a macro
  @<file>        read more arguments from <file>
  --incremental <dir>  reuse objects and functions
  --cache-limit <size>  remove the least recently used entries above a size
                 such as 500M or 2G
  --cache-report <dir>  show the size and use of a cache directory
  --cache-clean <dir>   remove entries that no current source can use
  --ripple       trace incremental dependencies and output changes
  --verify-objects  recompile and verify whole-object matches
  -Wall, -Wextra, -W<name>, -Wno-<name>  choose the warnings
  -Werror, -Werror=<name>  treat warnings as errors
  -w             report no warnings
  -fdiagnostics-color=<when>  auto, always or never
  --stats        report compilation times and counters on stderr
  -h, --help     show this help
  -V, --version  show the version";

/// Stack for the thread that compiles. Parsing and code generation recurse
/// once per nesting level of the source, up to `parser::MAX_DEPTH` levels,
/// which needs more than the stack a main thread gets by default. Only the
/// part that is actually used takes up memory.
const COMPILE_STACK_SIZE: usize = 256 << 20;

enum Product {
    Output(Vec<u8>),
    Object(Vec<u8>),
}

fn main() -> ExitCode {
    // Never open a different file by replacing undecodable path bytes.
    let Ok(args) = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect::<Result<Vec<_>, _>>()
    else {
        eprintln!("kqcc: error: command-line arguments must be valid UTF-8");
        return ExitCode::from(2);
    };
    let opts = match options::parse(args) {
        Ok(Some(opts)) => opts,
        Ok(None) => return ExitCode::SUCCESS,
        Err(msg) => {
            diag::print(&format!("kqcc: error: {msg}\nTry 'kqcc --help'."));
            return ExitCode::from(2);
        }
    };

    let start = opts.stats.then(std::time::Instant::now);
    if let Err(message) = stats::collect(opts.stats, || build(&opts)) {
        diag::print(message.trim_end());
        return ExitCode::FAILURE;
    }
    if let Some(start) = start {
        stats::report(start);
    }
    ExitCode::SUCCESS
}

type InputFiles = HashSet<(u64, u64)>;

fn manage_cache(task: &CacheTask, limit: Option<u64>) -> Result<(), String> {
    let (CacheTask::Report(dir) | CacheTask::Clean(dir)) = task;
    let result = match task {
        CacheTask::Report(_) => usage::report(dir, limit),
        CacheTask::Clean(_) => usage::clean(dir, limit).and_then(|()| usage::report(dir, limit)),
    };
    let write = |text: String| io::stdout().lock().write_all(text.as_bytes());
    result
        .map_err(|e| format!("kqcc: error: cannot read cache '{}': {e}", dir.display()))
        .and_then(|text| write(text).map_err(|e| format!("kqcc: error: cannot write stdout: {e}")))
}

fn build(opts: &Options) -> Result<(), String> {
    if let Some(task) = &opts.cache_task {
        return manage_cache(task, opts.cache_limit);
    }
    // A missing input must not let an earlier cache read error mask
    // the source diagnostic. Single-file builds need no preflight walk.
    let cache_enabled = opts.incremental.is_none()
        || opts.inputs.len() == 1
        || opts.inputs.iter().all(|input| fs::metadata(input).is_ok());
    let compiled = compile_all(opts, cache_enabled)?;
    // Workers record the identity of each open input, including headers.
    let mut inputs = std::mem::take(&mut *opts.pp.inputs.lock().unwrap());
    // The linker reads shared libraries later and only in part.
    for library in &opts.link.libraries {
        if let Ok(info) = fs::metadata(&library.path) {
            inputs.insert((info.dev(), info.ino()));
        }
    }
    let mut products = Vec::with_capacity(compiled.len());
    let (mut counts, mut grew) = ((0, 0), false);
    for Compiled {
        product,
        functions: update,
        trace,
        validation,
        restored,
    } in compiled
    {
        match restored {
            Some(true) => counts.0 += 1,
            Some(false) => counts.1 += 1,
            None => (),
        }
        grew |= update.is_some() || validation.is_some() || trace.is_some();
        if let Some((path, bytes)) = update {
            Metric::CacheWrite.time(|| cache::write(&inputs, "function", &path, &bytes))?;
        }
        if let Some((path, bytes)) = validation {
            Metric::ObjectWrite.time(|| cache::write(&inputs, "validation", &path, &bytes))?;
        }
        if let Some((path, bytes)) = trace {
            cache::write(&inputs, "ripple", &path, &bytes)?;
        }
        products.push(product);
    }
    if let Some(dir) = &opts.incremental {
        if counts != (0, 0) {
            usage::count(dir, counts.0, counts.1, &inputs);
        }
        if let Some(limit) = opts.cache_limit.filter(|_| grew) {
            Metric::CacheWrite
                .time(|| usage::limit(dir, limit, &inputs))
                .map_err(|e| format!("kqcc: error: cannot limit cache '{}': {e}", dir.display()))?;
        }
    }
    let write = |path: &Path, bytes: &[u8], kind| {
        Metric::Write
            .time(|| write_output(&inputs, path, bytes, kind))
            .map_err(|e| format!("kqcc: error: cannot write '{}': {e}", path.display()))
    };
    if let Some(headers) = &opts.pp.dependencies {
        let headers = headers.lock().unwrap();
        let mut rules = Vec::new();
        for source in &opts.inputs {
            let object = match &opts.output {
                // -M writes the rules there, not an object.
                Some(path) if opts.mode == Mode::Object => path.clone(),
                _ => object_path(source)?,
            };
            let headers = headers
                .get(source_name(source))
                .map_or(&[][..], Vec::as_slice);
            let contents = opts
                .deps
                .render(&object, source, headers)
                .map_err(|e| format!("kqcc: error: {e}"))?;
            if opts.mode == Mode::Dependencies {
                rules.extend(contents);
                continue;
            }
            let path = opts.deps.output(&object);
            let parent = |p: &Path| p.parent().and_then(|dir| dir.join(".").canonicalize().ok());
            if path.file_name() == object.file_name()
                && parent(&path) == parent(&object)
                && !is_device(&path)
            {
                return Err("kqcc: error: dependency and object output are the same file".into());
            }
            write(&path, &contents, Output::Text)?;
        }
        if opts.mode == Mode::Dependencies {
            return match opts.deps.file.as_ref().or(opts.output.as_ref()) {
                Some(path) => write(path, &rules, Output::Text),
                None => print(&rules),
            };
        }
    }
    if opts.mode == Mode::Executable {
        let path = opts.output.as_deref().unwrap_or(Path::new("a.out"));
        if let [Product::Output(bytes)] = products.as_slice() {
            return write(path, bytes, Output::Executable);
        }
        let objects = opts
            .inputs
            .iter()
            .zip(&products)
            .map(|(name, product)| (name.as_str(), product.bytes()))
            .collect::<Vec<_>>();
        let mut map = String::new();
        let mut warnings = Vec::new();
        let bytes = Metric::Link
            .time(|| {
                if opts.link.relocatable {
                    return linker::combine(&objects);
                }
                let linked = linker::link(&objects, &opts.link, opts.map.is_some())?;
                map = linked.map;
                warnings = linked.warnings;
                Ok(linked.bytes)
            })
            .map_err(|e| format!("kqcc: error: link failed: {e}"))?;
        report(opts, warnings);
        let kind = if opts.link.relocatable {
            Output::Object
        } else {
            Output::Executable
        };
        write(path, &bytes, kind)?;
        return match &opts.map {
            Some(path) => write(path, map.as_bytes(), Output::Text),
            None => Ok(()),
        };
    }
    for (input, product) in opts.inputs.iter().zip(&products) {
        let bytes = product.bytes();
        if let Some(output) = &opts.output {
            let kind = if opts.mode == Mode::Object {
                Output::Object
            } else {
                Output::Text
            };
            write(output, bytes, kind)?;
        } else if opts.mode == Mode::Object {
            write(&object_path(input)?, bytes, Output::Object)?;
        } else {
            print(bytes)?;
        }
    }
    Ok(())
}

fn print(bytes: &[u8]) -> Result<(), String> {
    Metric::Write
        .time(|| io::stdout().lock().write_all(bytes))
        .map_err(|e| format!("kqcc: error: cannot write stdout: {e}"))
}

// Configure scripts send output they do not need to /dev/null.
fn is_device(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|info| info.file_type().is_char_device())
}

impl Product {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Object(bytes) | Self::Output(bytes) => bytes,
        }
    }
}

fn compile(
    mut lexer: lexer::Lexer<'_, '_>,
    object: bool,
    debug: Option<&str>,
    mut cache: Option<&mut Cache<'_>>,
) -> Result<Product, Error> {
    if let Some(cache) = &mut cache {
        lexer.record_input();
        cache.parse_bodies = lexer.checks();
    }
    let mut parser = Metric::Parse.time(|| Parser::new(lexer))?;
    parser.debug = debug.is_some();
    let mut codegen = Codegen::new();
    // One tree, reused: each function is parsed, turned into code and
    // forgotten before the next one is read.
    let mut ast = ast::Ast::default();
    while let Some(definition) = Metric::Parse
        .time(|| parser.next_function(&mut ast, cache.as_deref_mut()))
        .map_err(|e| parser.explain(e))?
    {
        match definition {
            parser::Definition::Parsed(func) => {
                codegen.function(&func, &ast, &parser, cache.as_deref_mut())
            }
            parser::Definition::Cached(id, hit) => hit.emit(&mut codegen, id),
        }
        Metric::Functions.add(1);
    }
    Metric::Emit.time(|| codegen.remove_unused(&parser.internal_inline(), parser.data()));
    let lines = debug.map(|input| Metric::Emit.time(|| parser.lines(input, &codegen.lines)));
    let unit = Metric::Parse.time(|| parser.finish(object))?;
    Metric::Emit.time(|| match unit {
        TranslationUnit::Direct(main, data, symbols) => Ok(Product::Output(elf::executable(
            codegen.finish(main, data)?,
            &symbols,
        )?)),
        TranslationUnit::Object {
            names,
            globals,
            data,
        } => codegen
            .object(data, &names, &globals, lines.as_ref())
            .map(Product::Object),
    })
}

fn source_name(input: &str) -> &str {
    if input == "-" { "<stdin>" } else { input }
}

fn read_stdin(opts: &Options) -> io::Result<Vec<u8>> {
    let mut stdin = io::stdin().lock();
    // A redirected file is an input like any other.
    if let Ok(info) = fs::metadata("/dev/stdin") {
        opts.pp
            .inputs
            .lock()
            .unwrap()
            .insert((info.dev(), info.ino()));
    }
    let mut src = Vec::new();
    stdin.read_to_end(&mut src)?;
    Ok(src)
}

struct Compiled {
    product: Product,
    functions: Option<(PathBuf, Vec<u8>)>,
    trace: Option<(PathBuf, Vec<u8>)>,
    validation: Option<(PathBuf, Vec<u8>)>,
    // Whether a whole-object record matched, if one was looked for.
    restored: Option<bool>,
}

impl Compiled {
    fn plain(product: Product) -> Self {
        Self {
            product,
            functions: None,
            trace: None,
            validation: None,
            restored: None,
        }
    }
}

fn process(
    input: &str,
    opts: &Options,
    cache_enabled: bool,
    warnings: &mut Vec<String>,
) -> Result<Compiled, String> {
    let src = Metric::Read
        .time(|| -> io::Result<_> {
            if input == "-" {
                return read_stdin(opts);
            }
            let file = fs::File::open(input)?;
            let info = file.metadata()?;
            opts.pp
                .inputs
                .lock()
                .unwrap()
                .insert((info.dev(), info.ino()));
            preprocess::contents(file, info.len())
        })
        .map_err(|e| format!("kqcc: error: cannot read '{input}': {e}"))?;
    Metric::InputBytes.add(src.len());
    if src.len() >= u32::MAX as usize {
        return Err(format!(
            "kqcc: error: '{input}' is too large (4 GiB or more)"
        ));
    }
    if link_input(input) {
        return Ok(Compiled::plain(Product::Object(src)));
    }
    // The cache names its entries after the source file.
    let input = source_name(input);
    let Some(dir) = opts.incremental.as_deref().filter(|_| {
        cache_enabled
            && input != "<stdin>"
            && !matches!(opts.mode, Mode::Preprocess | Mode::Dependencies)
    }) else {
        return translate(input, src, opts, warnings, None, None).map(Compiled::plain);
    };
    let mut check = if opts.objects() {
        Metric::ObjectCheck.time(|| Validation::start(dir, input, &src, &opts.pp))
    } else {
        None
    };
    if let Some(record) = check.as_mut().filter(|_| !opts.verify_objects) {
        if let Some(hit) = record.restore(input, &opts.pp, warnings) {
            let mut compiled = Compiled::plain(Product::Object(hit.object));
            compiled.validation = hit.update;
            compiled.restored = Some(true);
            if opts.ripple {
                let path = record.trace_path();
                let trace = ripple::Ripple::default();
                compiled.trace = trace.report(input, path, compiled.product.bytes(), warnings);
            }
            return Ok(compiled);
        }
    }
    // Cached functions have no line information, and an edit can move them.
    if opts.pp.debug {
        let product = translate(input, src, opts, warnings, None, check.as_ref())?;
        let mut compiled = Compiled::plain(product);
        compiled.restored = check.is_some().then_some(false);
        compiled.validation = check.and_then(|check| {
            Metric::ObjectCheck.time(|| check.finish(compiled.product.bytes(), warnings))
        });
        return Ok(compiled);
    }
    let mut bytes = Default::default();
    let mut cache = Cache::open(dir, input, &mut bytes)
        .map_err(|e| format!("kqcc: error: cannot read function cache for '{input}': {e}"))?;
    cache.trace = opts.ripple.then(Default::default);
    let product = translate(input, src, opts, warnings, Some(&mut cache), check.as_ref())?;
    let restored = check.is_some().then_some(false);
    let validation = check
        .and_then(|check| Metric::ObjectCheck.time(|| check.finish(product.bytes(), warnings)));
    let trace = cache.trace.as_ref().and_then(|t| {
        t.borrow()
            .report(input, cache.trace_path(), product.bytes(), warnings)
    });
    let functions = Metric::CachePack.time(|| cache.finish());
    Ok(Compiled {
        product,
        functions,
        trace,
        validation,
        restored,
    })
}

fn translate(
    input: &str,
    src: Vec<u8>,
    opts: &Options,
    warnings: &mut Vec<String>,
    cache: Option<&mut Cache<'_>>,
    validation: Option<&Validation>,
) -> Result<Product, String> {
    let object = opts.objects();
    let raw = matches!(opts.mode, Mode::Preprocess | Mode::Dependencies);
    let debug = opts.pp.debug.then_some(input);
    let timer = Metric::Preprocess.start();
    let trace = cache.as_deref().and_then(|c| c.trace.clone());
    let assembly = assembly_input(input);
    if !raw && !assembly && !preprocess::needed(&src, &opts.pp) {
        if let Some(trace) = trace {
            trace.borrow_mut().source(&src);
        }
        drop(timer);
        return compile(lexer::Lexer::new(&src), object, debug, cache)
            .map_err(|e| e.render(input, &src));
    }
    let mut pp = preprocess::Preprocessor::new(input, src, &opts.pp, warnings)?;
    pp.validation = validation;
    pp.trace(trace);
    pp.include_forced();
    if assembly {
        pp.define_assembler()?;
    }
    if raw {
        return pp.text().map(Product::Output);
    }
    if assembly {
        // Portable projects guard these files by architecture and compiler.
        // kqcc has no assembler, so only accept one that selects nothing.
        // A line that starts with # is a comment there.
        let text = pp.text()?;
        let mut lines = text.split(|&b| b == b'\n').map(<[u8]>::trim_ascii);
        if !lines.all(|line| line.is_empty() || line.starts_with(b"#")) {
            return Err(format!("kqcc: error: '{input}': assembly is unsupported"));
        }
        drop(timer);
        return compile(lexer::Lexer::new(b""), object, None, cache)
            .map_err(|e| e.render(input, b""));
    }
    drop(timer);
    pp.with_tokens(|lexer| compile(lexer, object, debug, cache))
}

fn report(opts: &Options, warnings: Vec<String>) {
    for message in warnings {
        // The report of --ripple shares the list, but is no warning.
        if !opts.pp.warnings.silent() || message.starts_with("ripple: ") {
            diag::print(&message);
        }
    }
}

fn compile_all(opts: &Options, cache_enabled: bool) -> Result<Vec<Compiled>, String> {
    let count = opts.inputs.len();
    if count == 1 && linux::compiler_stack(COMPILE_STACK_SIZE) {
        let mut warnings = Vec::new();
        let result = process(&opts.inputs[0], opts, cache_enabled, &mut warnings);
        report(opts, warnings);
        return result.map(|product| vec![product]);
    }
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        let mut workers = Vec::new();
        for _ in 0..opts.jobs.min(count) {
            let worker = thread::Builder::new()
                .stack_size(COMPILE_STACK_SIZE)
                .spawn_scoped(scope, || {
                    stats::collect(opts.stats, || {
                        let mut done = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(input) = opts.inputs.get(i) else {
                                break;
                            };
                            let mut warnings = Vec::new();
                            let result = process(input, opts, cache_enabled, &mut warnings);
                            done.push((i, warnings, result));
                        }
                        done
                    })
                })
                .map_err(|e| format!("kqcc: error: cannot start the compiler thread: {e}"))?;
            workers.push(worker);
        }
        // Both the link order and the first error must be independent of scheduling.
        let mut results = Vec::with_capacity(count);
        for worker in workers {
            results.extend(
                worker
                    .join()
                    .unwrap_or_else(|p| std::panic::resume_unwind(p)),
            );
        }
        results.sort_unstable_by_key(|(i, ..)| *i);
        results
            .into_iter()
            .map(|(_, warnings, result)| {
                report(opts, warnings);
                result
            })
            .collect()
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Output {
    Cache,
    Text,
    Object,
    Executable,
}

fn directory(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

// Find where a symbolic link leads, even if nothing is there yet. The caller
// has ruled out a loop. Links in /proc, such as the one behind /dev/stdout,
// stand for an open file and not for its name, so there is no path for them.
fn follow(link: &Path) -> io::Result<Option<PathBuf>> {
    let mut path = link.to_owned();
    while fs::symlink_metadata(&path).is_ok_and(|info| info.is_symlink()) {
        let dir = directory(&path).canonicalize()?;
        if dir.starts_with("/proc") {
            return Ok(None);
        }
        path = dir.join(fs::read_link(&path)?);
    }
    Ok(Some(path))
}

// Replacing a file by renaming makes ext4 allocate and flush the new blocks
// right away. A missing cache entry is only a miss, so remove the old one
// once the new contents are complete.
fn write_output(inputs: &InputFiles, output: &Path, bytes: &[u8], kind: Output) -> io::Result<()> {
    let in_place = |path: &Path| {
        fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(path)?
            .write_all(bytes)
    };
    let mut link = false;
    let dest = fs::symlink_metadata(output).and_then(|info| {
        link = info.is_symlink();
        if link { fs::metadata(output) } else { Ok(info) }
    });
    let dest = match dest {
        Ok(dest) => {
            if kind != Output::Cache && dest.file_type().is_char_device() {
                return in_place(output);
            }
            if inputs.contains(&(dest.dev(), dest.ino())) {
                return Err(io::Error::other("input and output are the same file"));
            }
            Some(dest)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut target = None;
    if link && kind != Output::Cache {
        let Some(path) = follow(output)? else {
            return in_place(output);
        };
        // Like gcc, write text through a link, but replace a link to an
        // older object or executable, which may belong to another tree.
        if kind == Output::Text || dest.as_ref().is_none_or(|dest| dest.len() == 0) {
            target = Some(path);
        }
    }
    let output = target.as_deref().unwrap_or(output);
    if dest.is_some_and(|dest| !dest.is_file()) {
        return Err(io::Error::other("output is not a regular file"));
    }

    let publish = |temp: &Path| {
        if kind == Output::Cache {
            let _ = fs::remove_file(output);
        }
        fs::rename(temp, output)
    };
    let permissions = if kind == Output::Executable {
        0o755
    } else {
        0o644
    };
    let parent = directory(output);
    // An unnamed file is invisible until the complete write succeeds.
    // Close it before the rename so an immediate exec cannot hit ETXTBSY.
    if let Ok(mut file) = fs::OpenOptions::new()
        .write(true)
        .custom_flags(linux::O_TMPFILE)
        .mode(permissions)
        .open(parent)
    {
        file.write_all(bytes)?;
        for attempt in 0..16 {
            let temp = output.with_file_name(format!(".kqcc-{}-{attempt}", std::process::id()));
            if temp == output {
                continue;
            }
            match linux::name_file(&file, &temp) {
                Ok(()) => {
                    drop(file);
                    return publish(&temp).inspect_err(|_| {
                        let _ = fs::remove_file(&temp);
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => break,
            }
        }
    }

    // Some kernels and filesystems cannot link unnamed files.
    let mut attempt = 0;
    let dir = loop {
        let dir = output.with_file_name(format!(".kqcc-{}-{attempt}", std::process::id()));
        attempt += 1;
        if dir == output {
            continue;
        }
        match fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => break dir,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let temp = dir.join("output");
    let result = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(permissions)
        .open(&temp)
        .and_then(|mut file| file.write_all(bytes))
        .and_then(|()| publish(&temp));
    // A successful rename leaves the directory empty. On failure only
    // the temporary file can remain, so neither path needs a directory walk.
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    let _ = fs::remove_dir(dir);
    result
}
