# kqcc

[![CI](https://github.com/KaroqDave/CompilerKQ/actions/workflows/ci.yml/badge.svg)](https://github.com/KaroqDave/CompilerKQ/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/platform-x86--64%20Linux-blue)](#requirements)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)

A small, fast C compiler for x86-64 Linux, written in Rust with no dependencies.

kqcc turns C source straight into a runnable program. It writes the machine
code and the executable file itself, so no assembler and no linker run. The aim
is to compile as fast as possible; making the compiled program fast is left to
gcc and clang.

> [!NOTE]
> **kqcc is at the very start.** Today it compiles functions that return an
> integer constant, and nothing else: no variables, no expressions, no
> `#include`. The [roadmap](#roadmap) shows what comes next. Everything it does
> not understand yet is reported as an error, never silently accepted.

## Example

```console
$ cat answer.c
int main(void) { return 42; }

$ kqcc answer.c -o answer
$ ./answer; echo $?
42
```

The resulting file is 198 bytes: 176 bytes of ELF headers and these 22 bytes of
code.

```asm
xor   %ebp,%ebp       ; program entry: mark the outermost stack frame
call  main
mov   %eax,%edi       ; main's return value becomes the exit status
mov   $231,%eax       ; exit_group
syscall

main:
mov   $42,%eax
ret
```

Mistakes are reported with the place they were found:

```console
$ kqcc broken.c
broken.c:1:28: error: expected ';', found '}'
    1 | int main(void) { return 42 }
      |                            ^
```

## What works today

- Functions that return `int` and take no parameters, including `main`.
- `return` with an integer constant: decimal, hexadecimal (`0x2A`) or octal
  (`052`), with the `u`, `l` and `ll` suffixes.
- Running off the end of `main` returns 0, as the C standard requires.
- `//` and `/* */` comments.
- Statically linked ELF executables, written directly.

## Requirements

- x86-64 Linux. kqcc itself and the programs it produces run nowhere else.
- [Rust](https://www.rust-lang.org/tools/install) 1.85 or newer, to build it.
- gcc, only to run the test suite.

## Build

```sh
git clone https://github.com/KaroqDave/CompilerKQ.git
cd CompilerKQ
cargo build --release
```

The compiler is then at `target/release/kqcc`. To put it on your `PATH`
instead:

```sh
cargo install --path .
```

## Usage

```
kqcc <file.c> [-o <output>]

  -o <output>    write the executable to <output> (default: a.out)
  -h, --help     show this help
  -V, --version  show the version
```

kqcc takes one source file and writes one executable. Its exit status is 0 on
success, 1 when the source has an error or a file cannot be read or written,
and 2 when the command line is wrong.

## How it works

| Stage | File | What it does |
|-------|------|--------------|
| Lexer | [`src/lexer.rs`](src/lexer.rs) | Splits the source into tokens on demand. A token is a position and a length, so lexing allocates nothing. |
| Parser | [`src/parser.rs`](src/parser.rs) | Recursive descent, straight from tokens to a syntax tree. |
| Code generator | [`src/codegen.rs`](src/codegen.rs) | Emits x86-64 machine code from the tree, plus the few instructions that call `main` and exit. |
| ELF writer | [`src/elf.rs`](src/elf.rs) | Wraps the code in an ELF header and two program headers. |
| Diagnostics | [`src/diag.rs`](src/diag.rs) | Turns a byte offset into `file:line:col`, the source line and a caret. |

There is no intermediate representation and no optimiser. A function is
parsed, turned into machine code and forgotten.

## Testing

```sh
cargo test
```

The tests are C files, and gcc is the reference:

- Every program in [`tests/run`](tests/run) is compiled with both kqcc and gcc.
  The two executables must exit with the same status and print the same output.
- Every program in [`tests/errors`](tests/errors) must be rejected, with the
  message and position named on its first line.

[CONTRIBUTING.md](CONTRIBUTING.md) explains how to add one.

## Roadmap

- [x] **1. A running program.** `return 42` becomes a static ELF executable.
- [ ] **2. Expressions and control flow.** Arithmetic, local variables, `if`,
      loops, function calls.
- [ ] **3. Data.** Pointers, arrays, structs, strings, globals.
- [ ] **4. Preprocessor.** `#include`, `#define` and the rest, up to a hello
      world through the system's `<stdio.h>`. Until kqcc has its own linker,
      this step writes object files and hands them to the system linker.
- [ ] **5. The rest of C11.** Unions, bitfields, floating point, variadic
      functions, function pointers, initialisers.
- [ ] **6. Real programs.** Lua, then SQLite.
- [ ] **7. Benchmarks** against `gcc -O0`, `clang -O0` and `tcc`.
- [ ] **8. Built-in linker and parallel compilation.**

There are no speed figures yet. A fair comparison needs programs larger than
kqcc can compile today.

### Not planned

- Optimisation. kqcc competes with `gcc -O0` on how long compiling takes.
- Other operating systems or processors.
- C++.

## Contributing

Bug reports and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md)
for how to build, test and submit a change, and [SECURITY.md](SECURITY.md) for
reporting a vulnerability.

## License

[MIT](LICENSE)
