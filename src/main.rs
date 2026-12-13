//! kqcc: a small, fast C compiler for x86-64 Linux.

mod ast;
mod codegen;
mod diag;
mod elf;
mod lexer;
mod object;
mod parser;
mod preprocess;
mod types;

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::thread;

use codegen::Codegen;
use diag::Error;
use parser::{Parser, TranslationUnit};

const USAGE: &str = "\
usage: kqcc [options] <file.c>

options:
  -o <output>    write to <output> (default: a.out, <file>.o or stdout)
  -E             preprocess only
  -c             write a relocatable ELF object without linking
  -I <dir>       search <dir> before system headers
  -D <name>[=value]  define a macro (default value: 1)
  -U <name>      undefine a macro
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
    input: String,
    output: Option<PathBuf>,
    mode: Mode,
    pp: preprocess::Options,
}

enum Product {
    Output(Vec<u8>),
    Link(Vec<u8>),
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("kqcc {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let opts = match parse_args(args) {
        Ok(opts) => opts,
        Err(msg) => {
            eprintln!("kqcc: error: {msg}\nTry 'kqcc --help'.");
            return ExitCode::from(2);
        }
    };

    let src = match fs::read(&opts.input) {
        Ok(src) => src,
        Err(e) => {
            eprintln!("kqcc: error: cannot read '{}': {e}", opts.input);
            return ExitCode::FAILURE;
        }
    };
    if src.len() >= u32::MAX as usize {
        eprintln!("kqcc: error: '{}' is too large (4 GiB or more)", opts.input);
        return ExitCode::FAILURE;
    }

    let product = match compile_on_big_stack(&src, &opts) {
        Ok(product) => product,
        Err(message) => {
            eprint!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let result = match (&opts.output, product) {
        (None, Product::Output(bytes)) => io::stdout().lock().write_all(&bytes),
        (Some(path), product) => write_output(&opts.input, path, product, opts.mode),
        (None, Product::Link(_)) => unreachable!("linking requires an output path"),
    };
    if let Err(e) = result {
        let path = opts.output.as_deref().unwrap_or(Path::new("stdout"));
        eprintln!("kqcc: error: cannot write '{}': {e}", path.display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn compile(src: &[u8], object: bool) -> Result<Product, Error> {
    let mut parser = Parser::new(src)?;
    let mut codegen = Codegen::new();
    // One tree, reused: each function is parsed, turned into code and
    // forgotten before the next one is read.
    let mut ast = ast::Ast::default();
    while let Some(func) = parser.next_function(&mut ast)? {
        codegen.function(&func, &ast);
    }
    match parser.finish(object)? {
        TranslationUnit::Direct(main, data, symbols) => Ok(Product::Output(elf::executable(
            codegen.finish(main, data)?,
            &symbols,
        )?)),
        TranslationUnit::Object {
            names,
            globals,
            data,
        } => {
            let bytes = codegen.object(data, &names, &globals)?;
            Ok(if object {
                Product::Output(bytes)
            } else {
                Product::Link(bytes)
            })
        }
    }
}

fn process(src: &[u8], opts: &Options) -> Result<Product, String> {
    let raw = opts.mode == Mode::Preprocess;
    let object = opts.mode == Mode::Object;
    if !raw && !preprocess::needed(src, &opts.pp) {
        return compile(src, object).map_err(|e| e.render(&opts.input, src));
    }
    let output = preprocess::run(&opts.input, src, &opts.pp, raw)?;
    if raw {
        return Ok(Product::Output(output.bytes));
    }
    compile(&output.bytes, object).map_err(|e| output.render(&e))
}

fn compile_on_big_stack(src: &[u8], opts: &Options) -> Result<Product, String> {
    thread::scope(|scope| {
        let worker = thread::Builder::new()
            .stack_size(COMPILE_STACK_SIZE)
            .spawn_scoped(scope, || process(src, opts))
            .map_err(|e| format!("kqcc: error: cannot start the compiler thread: {e}\n"))?;
        // A panic in the compiler is a bug; let it surface as one.
        worker
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn parse_args(args: Vec<String>) -> Result<Options, String> {
    let mut input = None;
    let mut output = None;
    let mut mode = Mode::Executable;
    let mut pp = preprocess::Options::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if matches!(arg.as_str(), "-E" | "-c") {
            let next = if arg == "-E" {
                Mode::Preprocess
            } else {
                Mode::Object
            };
            if mode != Mode::Executable && mode != next {
                return Err("cannot combine '-c' and '-E'".into());
            }
            mode = next;
        } else if arg.starts_with("-I")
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
                "-o" => output = Some(PathBuf::from(value)),
                "-I" => pp.includes.push(PathBuf::from(value)),
                _ => pp.definitions.push((flag == "-D", value)),
            }
        } else if arg.starts_with('-') {
            return Err(format!("unknown option '{arg}'"));
        } else if input.replace(arg).is_some() {
            return Err("only one input file is supported".to_string());
        }
    }
    let input = input.ok_or("no input file")?;
    let output = output.or_else(|| match mode {
        Mode::Executable => Some(PathBuf::from("a.out")),
        Mode::Object => Some(PathBuf::from(Path::new(&input).file_name()?).with_extension("o")),
        Mode::Preprocess => None,
    });
    if output.is_none() && mode != Mode::Preprocess {
        return Err("invalid input filename".into());
    }
    Ok(Options {
        input,
        output,
        mode,
        pp,
    })
}

fn write_output(input: &str, output: &Path, product: Product, mode: Mode) -> io::Result<()> {
    match fs::metadata(output) {
        Ok(dest) => {
            let src = fs::metadata(input)?;
            if (src.dev(), src.ino()) == (dest.dev(), dest.ino()) {
                return Err(io::Error::other("input and output are the same file"));
            }
            if !dest.is_file() {
                return Err(io::Error::other("output is not a regular file"));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    // A private sibling directory lets the linker create its output without
    // exposing a partially written executable or replacing the old one.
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
    let result = match product {
        Product::Output(bytes) => fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(if mode == Mode::Executable {
                0o755
            } else {
                0o644
            })
            .open(&temp)
            .and_then(|mut file| file.write_all(&bytes)),
        Product::Link(bytes) => link(&dir, &bytes),
    }
    .and_then(|()| fs::rename(&temp, output));
    let _ = fs::remove_dir_all(dir);
    result
}

fn link(dir: &Path, object: &[u8]) -> io::Result<()> {
    fs::write(dir.join("input.o"), object)?;
    // The driver supplies startup objects, libc and the dynamic loader.
    // No C source or assembly is passed to the system toolchain.
    let result = Command::new("gcc")
        .current_dir(dir)
        .args(["-no-pie", "input.o", "-o", "output"])
        .output()
        .map_err(|e| io::Error::other(format!("cannot start gcc for linking: {e}")))?;
    if !result.status.success() {
        return Err(io::Error::other(format!(
            "link failed: {}",
            String::from_utf8_lossy(&result.stderr).trim_end()
        )));
    }
    Ok(())
}
