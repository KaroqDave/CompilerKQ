//! kqcc: a small, fast C compiler for x86-64 Linux.

mod ast;
mod codegen;
mod diag;
mod elf;
mod lexer;
mod parser;

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::process::ExitCode;
use std::thread;

use codegen::{Codegen, Image};
use diag::Error;
use parser::Parser;

const USAGE: &str = "\
usage: kqcc <file.c> [-o <output>]

options:
  -o <output>    write the executable to <output> (default: a.out)
  -h, --help     show this help
  -V, --version  show the version";

/// Stack for the thread that compiles. Parsing and code generation recurse
/// once per nesting level of the source, up to `parser::MAX_DEPTH` levels,
/// which needs more than the stack a main thread gets by default. Only the
/// part that is actually used takes up memory.
const COMPILE_STACK_SIZE: usize = 256 << 20;

struct Options {
    input: String,
    output: String,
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

    let image = match compile_on_big_stack(&src) {
        Ok(image) => image,
        Err(e) => {
            eprint!("{}", e.render(&opts.input, &src));
            return ExitCode::FAILURE;
        }
    };

    let exe = elf::executable(&image.code, image.entry);
    if let Err(e) = write_executable(&opts.output, &exe) {
        eprintln!("kqcc: error: cannot write '{}': {e}", opts.output);
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn compile(src: &[u8]) -> Result<Image, Error> {
    let mut parser = Parser::new(src)?;
    let mut codegen = Codegen::new();
    // One tree, reused: each function is parsed, turned into code and
    // forgotten before the next one is read.
    let mut ast = ast::Ast::default();
    while let Some(func) = parser.next_function(&mut ast)? {
        codegen.function(&func, &ast);
    }
    let main = parser.finish()?;
    codegen.finish(main)
}

fn compile_on_big_stack(src: &[u8]) -> Result<Image, Error> {
    thread::scope(|scope| {
        let worker = thread::Builder::new()
            .stack_size(COMPILE_STACK_SIZE)
            .spawn_scoped(scope, || compile(src))
            .map_err(|e| Error::global(format!("cannot start the compiler thread: {e}")))?;
        // A panic in the compiler is a bug; let it surface as one.
        worker
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn parse_args(args: Vec<String>) -> Result<Options, String> {
    let mut input = None;
    let mut output = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "-o" {
            output = Some(args.next().ok_or("missing file name after '-o'")?);
        } else if arg.starts_with('-') {
            return Err(format!("unknown option '{arg}'"));
        } else if input.replace(arg).is_some() {
            return Err("only one input file is supported".to_string());
        }
    }
    Ok(Options {
        input: input.ok_or("no input file")?,
        output: output.unwrap_or_else(|| "a.out".to_string()),
    })
}

fn write_executable(path: &str, bytes: &[u8]) -> io::Result<()> {
    // Remove the old file first: a program that is running cannot be
    // overwritten in place, and an existing file would keep its old mode.
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o755)
        .open(path)?
        .write_all(bytes)
}
