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
mod parser;
mod preprocess;
mod ripple;
mod scan;
mod stats;
mod types;

use crate::hash::HashSet;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use cache::usage;
use codegen::{Cache, Codegen};
use diag::Error;
use parser::{Parser, TranslationUnit};
use preprocess::Validation;
use stats::Metric;

const USAGE: &str = "\
usage: kqcc [options] <file.c|file.o|file.a> ...

options:
  -o <output>    write to <output> (default: a.out, <file>.o or stdout)
  -E             preprocess only
  -c             write a relocatable ELF object without linking
  -O0 -std=c11   select the default unoptimised C11 subset
  -g             write DWARF 5 line information (-g0 turns it off)
  -pthread       define _REENTRANT for glibc thread support
  -MMD           write Make dependencies for one -c input (omit system headers)
  -MF <path>     choose the dependency file (default: object path with .d)
  -MT <target>   set a Make target (-MQ quotes special characters)
  -MP            add empty rules for header dependencies
  -ldl           link the system dynamic loading library
  -j <jobs>      maximum concurrent compilations (default: available CPUs)
  -lm            link the system math library
  -lz            link the system zlib compression library
  -lresolv       link the system resolver library
  --start-group, --end-group  search enclosed archives until resolved
  -I <dir>       search <dir> before system headers
  -D <name>[=value]  define a macro (default value: 1)
  -U <name>      undefine a macro
  --incremental <dir>  reuse objects and functions
  --cache-limit <size>  remove the least recently used entries above a size
                 such as 500M or 2G
  --cache-report <dir>  show the size and use of a cache directory
  --cache-clean <dir>   remove entries that no current source can use
  --ripple       trace incremental dependencies and output changes
  --verify-objects  recompile and verify whole-object matches
  --stats        report compilation times and counters on stderr
  -h, --help     show this help
  -V, --version  show the version";

/// Stack for the thread that compiles. Parsing and code generation recurse
/// once per nesting level of the source, up to `parser::MAX_DEPTH` levels,
/// which needs more than the stack a main thread gets by default. Only the
/// part that is actually used takes up memory.
const COMPILE_STACK_SIZE: usize = 256 << 20;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Executable,
    Object,
    Preprocess,
}

struct Options {
    inputs: Vec<String>,
    jobs: usize,
    groups: Vec<std::ops::Range<usize>>,
    libraries: Vec<&'static str>,
    stats: bool,
    ripple: bool,
    verify_objects: bool,
    incremental: Option<PathBuf>,
    cache_limit: Option<u64>,
    cache_task: Option<CacheTask>,
    output: Option<PathBuf>,
    mode: Mode,
    pp: preprocess::Options,
    deps: dependencies::Dependencies,
}

enum CacheTask {
    Report(PathBuf),
    Clean(PathBuf),
}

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
    let opts = match parse_args(args) {
        Ok(Some(opts)) => opts,
        Ok(None) => return ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("kqcc: error: {msg}\nTry 'kqcc --help'.");
            return ExitCode::from(2);
        }
    };

    let start = opts.stats.then(std::time::Instant::now);
    if let Err(message) = stats::collect(opts.stats, || build(&opts)) {
        eprintln!("{}", message.trim_end());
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
    let inputs = std::mem::take(&mut *opts.pp.inputs.lock().unwrap());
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
    let write = |path: &Path, bytes: &[u8]| {
        Metric::Write
            .time(|| write_output(&inputs, path, bytes, Some(opts.mode)))
            .map_err(|e| format!("kqcc: error: cannot write '{}': {e}", path.display()))
    };
    if let Some(headers) = &opts.pp.dependencies {
        let source = &opts.inputs[0];
        let object = opts.output.clone().unwrap_or(object_path(source)?);
        let path = opts.deps.output(&object);
        let parent = |p: &Path| p.parent().and_then(|dir| dir.join(".").canonicalize().ok());
        if path.file_name() == object.file_name() && parent(&path) == parent(&object) {
            return Err("kqcc: error: dependency and object output are the same file".into());
        }
        let contents = opts
            .deps
            .render(&object, source, &headers.lock().unwrap())
            .map_err(|e| format!("kqcc: error: {e}"))?;
        write(&path, &contents)?;
    }
    if opts.mode == Mode::Executable {
        let path = opts.output.as_deref().unwrap_or(Path::new("a.out"));
        if let [Product::Output(bytes)] = products.as_slice() {
            return write(path, bytes);
        }
        let objects = opts
            .inputs
            .iter()
            .zip(&products)
            .map(|(name, product)| (name.as_str(), product.bytes()))
            .collect::<Vec<_>>();
        let bytes = Metric::Link
            .time(|| linker::link(&objects, &opts.libraries, &opts.groups))
            .map_err(|e| format!("kqcc: error: link failed: {e}"))?;
        return write(path, &bytes);
    }
    for (input, product) in opts.inputs.iter().zip(&products) {
        let bytes = product.bytes();
        if let Some(output) = &opts.output {
            write(output, bytes)?;
        } else if opts.mode == Mode::Object {
            write(&object_path(input)?, bytes)?;
        } else {
            Metric::Write
                .time(|| io::stdout().lock().write_all(bytes))
                .map_err(|e| format!("kqcc: error: cannot write stdout: {e}"))?;
        }
    }
    Ok(())
}

impl Product {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Object(bytes) | Self::Output(bytes) => bytes,
        }
    }
}

fn object_path(input: &str) -> Result<PathBuf, String> {
    let name = Path::new(input)
        .file_name()
        .ok_or("invalid input filename")?;
    Ok(Path::new(name).with_extension("o"))
}

fn link_input(path: &str) -> bool {
    path.ends_with(".o") || path.ends_with(".a")
}

fn compile(
    mut lexer: lexer::Lexer<'_, '_>,
    object: bool,
    debug: Option<&str>,
    mut cache: Option<&mut Cache<'_>>,
) -> Result<Product, Error> {
    if cache.is_some() {
        lexer.record_input();
    }
    let mut parser = Metric::Parse.time(|| Parser::new(lexer))?;
    parser.debug = debug.is_some();
    let mut codegen = Codegen::new();
    // One tree, reused: each function is parsed, turned into code and
    // forgotten before the next one is read.
    let mut ast = ast::Ast::default();
    while let Some(definition) =
        Metric::Parse.time(|| parser.next_function(&mut ast, cache.as_deref_mut()))?
    {
        match definition {
            parser::Definition::Parsed(func) => {
                codegen.function(&func, &ast, &parser, cache.as_deref_mut())
            }
            parser::Definition::Cached(id, hit) => hit.emit(&mut codegen, id),
        }
        Metric::Functions.add(1);
    }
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
    let Some(dir) = opts
        .incremental
        .as_deref()
        .filter(|_| cache_enabled && opts.mode != Mode::Preprocess)
    else {
        return translate(input, src, opts, warnings, None, None).map(Compiled::plain);
    };
    let mut check = if opts.mode == Mode::Object || opts.inputs.len() > 1 {
        Metric::ObjectCheck.time(|| Validation::start(dir, input, &src, &opts.pp))
    } else {
        None
    };
    if let Some(record) = check.as_mut().filter(|_| !opts.verify_objects) {
        if let Some(hit) = record.restore(&opts.pp, warnings) {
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
    let object = opts.mode == Mode::Object || opts.inputs.len() > 1;
    let raw = opts.mode == Mode::Preprocess;
    let debug = opts.pp.debug.then_some(input);
    let timer = Metric::Preprocess.start();
    let trace = cache.as_deref().and_then(|c| c.trace.clone());
    if !raw && !preprocess::needed(&src, &opts.pp) {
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
    if raw {
        return pp.text().map(Product::Output);
    }
    drop(timer);
    pp.with_tokens(|lexer| compile(lexer, object, debug, cache))
}

fn compile_all(opts: &Options, cache_enabled: bool) -> Result<Vec<Compiled>, String> {
    let count = opts.inputs.len();
    if count == 1 && linux::compiler_stack(COMPILE_STACK_SIZE) {
        let mut warnings = Vec::new();
        let result = process(&opts.inputs[0], opts, cache_enabled, &mut warnings);
        for message in warnings {
            eprintln!("{message}");
        }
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
                for message in warnings {
                    eprintln!("{message}");
                }
                result
            })
            .collect()
    })
}

fn parse_args(args: Vec<String>) -> Result<Option<Options>, String> {
    let mut inputs = Vec::new();
    let mut jobs = None;
    let mut libraries = Vec::new();
    let mut groups = Vec::new();
    let mut group = None;
    let mut stats = false;
    let mut ripple = false;
    let mut verify_objects = false;
    let mut incremental = None;
    let mut cache_limit = None;
    let mut cache_task = None;
    let mut output = None;
    let mut mode = Mode::Executable;
    let mut pp = preprocess::Options::default();
    let mut deps = dependencies::Dependencies::default();
    let mut pthread = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if matches!(arg.as_str(), "-h" | "--help") {
            println!("{USAGE}");
            return Ok(None);
        }
        if matches!(arg.as_str(), "-V" | "--version") {
            println!("kqcc {}", env!("CARGO_PKG_VERSION"));
            return Ok(None);
        }
        if matches!(arg.as_str(), "-O0" | "-std=c11") {
            continue;
        } else if arg.starts_with("-g") {
            // There is only one level of detail.
            pp.debug = match arg.as_str() {
                "-g0" | "-ggdb0" => false,
                "-g" | "-g1" | "-g2" | "-g3" | "-ggdb" | "-ggdb1" | "-ggdb2" | "-ggdb3"
                | "-gdwarf" | "-gdwarf-5" => true,
                "-gdwarf-4" => return Err("'-gdwarf-4' is unsupported, use '-gdwarf-5'".into()),
                _ => return Err(format!("unknown option '{arg}'")),
            };
        } else if arg == "-pthread" {
            pthread = true;
        } else if arg == "-MMD" {
            deps.enabled = true;
        } else if arg == "-MP" {
            deps.phony = true;
        } else if matches!(arg.get(..3), Some("-MF" | "-MT" | "-MQ")) {
            let flag = &arg[..3];
            let value = if arg.len() > 3 {
                arg[3..].to_owned()
            } else {
                args.next()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("missing argument after '{flag}'"))?
            };
            if flag == "-MF" {
                if value == "-" {
                    return Err("writing dependencies to stdout is unsupported".into());
                }
                deps.file = Some(PathBuf::from(value));
            } else {
                deps.target(&value, flag == "-MQ")?;
            }
        } else if matches!(arg.as_str(), "-E" | "-c") {
            let next = if arg == "-E" {
                Mode::Preprocess
            } else {
                Mode::Object
            };
            if mode != Mode::Executable && mode != next {
                return Err("cannot combine '-c' and '-E'".into());
            }
            mode = next;
        } else if matches!(arg.as_str(), "--start-group" | "-Wl,--start-group") {
            if group.replace(inputs.len()).is_some() {
                return Err("nested archive group".into());
            }
        } else if matches!(arg.as_str(), "--end-group" | "-Wl,--end-group") {
            let start = group.take().ok_or("unmatched --end-group")?;
            if start != inputs.len() {
                groups.push(start..inputs.len());
            }
        } else if arg.starts_with("-l") {
            let library = match arg.as_str() {
                "-lm" => "libm.so.6",
                "-ldl" => "libdl.so.2",
                "-lz" => "libz.so.1",
                "-lresolv" => "libresolv.so.2",
                _ => return Err(format!("unknown option '{arg}'")),
            };
            if !libraries.contains(&library) {
                libraries.push(library);
            }
        } else if arg == "--ripple" {
            ripple = true;
        } else if arg == "--incremental" {
            let dir = args
                .next()
                .filter(|s| !s.is_empty())
                .ok_or("missing directory after '--incremental'")?;
            incremental = Some(PathBuf::from(dir));
        } else if arg == "--cache-limit" {
            let value = args.next().unwrap_or_default();
            let limit = usage::size(&value);
            cache_limit = Some(limit.ok_or("'--cache-limit' requires a size such as 500M or 2G")?);
        } else if matches!(arg.as_str(), "--cache-report" | "--cache-clean") {
            let dir = args.next().filter(|s| !s.is_empty()).map(PathBuf::from);
            let dir = dir.ok_or_else(|| format!("missing directory after '{arg}'"))?;
            let task = if arg == "--cache-clean" {
                CacheTask::Clean(dir)
            } else {
                CacheTask::Report(dir)
            };
            if cache_task.replace(task).is_some() {
                return Err("only one cache command is allowed".into());
            }
        } else if arg == "--verify-objects" {
            verify_objects = true;
        } else if arg == "--stats" {
            stats = true;
        } else if arg.starts_with("-j")
            || arg.starts_with("-I")
            || arg.starts_with("-D")
            || arg.starts_with("-U")
            || arg.starts_with("-o")
        {
            let flag = &arg[..2];
            let value = if arg.len() > 2 {
                arg[2..].to_string()
            } else {
                args.next()
                    .ok_or_else(|| format!("missing argument after '{flag}'"))?
            };
            match flag {
                "-j" => {
                    jobs = Some(
                        value
                            .parse::<usize>()
                            .ok()
                            .filter(|n| *n > 0)
                            .ok_or("'-j' requires a positive integer")?,
                    )
                }
                "-o" => output = Some(PathBuf::from(value)),
                "-I" => pp.includes.push(PathBuf::from(value)),
                _ => pp.definitions.push((flag == "-D", value)),
            }
        } else if arg.starts_with('-') {
            return Err(format!("unknown option '{arg}'"));
        } else {
            inputs.push(arg);
        }
    }
    if group.is_some() {
        return Err("missing --end-group".into());
    }
    if cache_task.is_some() {
        if !inputs.is_empty() || incremental.is_some() {
            return Err("cache commands cannot be combined with a build".into());
        }
    } else if cache_limit.is_some() && incremental.is_none() {
        return Err("'--cache-limit' requires '--incremental'".into());
    } else if inputs.is_empty() {
        return Err("no input file".into());
    }
    if mode != Mode::Executable {
        if !groups.is_empty() || !libraries.is_empty() || inputs.iter().any(|s| link_input(s)) {
            return Err("object files, archives and library options require linking".into());
        }
        if inputs.len() > 1 && output.is_some() {
            return Err("cannot use '-o' with multiple inputs and '-c' or '-E'".into());
        }
    }
    if mode == Mode::Object && output.is_none() {
        let mut paths = HashSet::default();
        for input in &inputs {
            let path = object_path(input)?;
            if !paths.insert(path.clone()) {
                return Err(format!("multiple inputs write '{}'", path.display()));
            }
        }
    }
    if ripple && (incremental.is_none() || mode == Mode::Preprocess) {
        return Err("--ripple requires --incremental and compilation".into());
    }
    if ripple && pp.debug {
        return Err("--ripple traces function reuse, which '-g' turns off".into());
    }
    if pthread {
        pp.definitions.insert(0, (true, "_REENTRANT=1".into()));
    }
    if deps.enabled {
        if mode != Mode::Object || inputs.len() != 1 {
            return Err("'-MMD' requires '-c' with one source file".into());
        }
        pp.dependencies = Some(Default::default());
    } else if deps.has_options() {
        return Err("dependency options require '-MMD'".into());
    }
    let shared = inputs.iter().filter(|s| !link_input(s)).count() > 1;
    if shared {
        pp.cache = Some(preprocess::Cache::default());
    }
    let jobs = jobs.unwrap_or_else(|| {
        if inputs.len() == 1 {
            1
        } else {
            thread::available_parallelism().map_or(1, usize::from)
        }
    });
    Ok(Some(Options {
        inputs,
        jobs,
        libraries,
        groups,
        stats,
        ripple,
        verify_objects,
        incremental,
        cache_limit,
        cache_task,
        output,
        mode,
        pp,
        deps,
    }))
}

// Pass no mode for a cache entry. Replacing a file by renaming makes ext4
// allocate and flush the new blocks right away. A missing entry is only a
// cache miss, so remove the old one once the new contents are complete.
fn write_output(
    inputs: &InputFiles,
    output: &Path,
    bytes: &[u8],
    mode: Option<Mode>,
) -> io::Result<()> {
    let publish = |temp: &Path| {
        if mode.is_none() {
            let _ = fs::remove_file(output);
        }
        fs::rename(temp, output)
    };
    match fs::metadata(output) {
        Ok(dest) => {
            if inputs.contains(&(dest.dev(), dest.ino())) {
                return Err(io::Error::other("input and output are the same file"));
            }
            if !dest.is_file() {
                return Err(io::Error::other("output is not a regular file"));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    let permissions = if mode == Some(Mode::Executable) {
        0o755
    } else {
        0o644
    };
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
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
