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
> **kqcc is at an early stage.** It compiles integer and pointer code, including
> programs that use arrays, structs, strings and globals. There is no `#include`
> or standard library yet, so a program reports its result through its exit
> status. The [roadmap](#roadmap) shows what comes next.

## Example

```console
$ cat primes.c
int is_prime(int n) {
    if (n < 2) return 0;
    for (int d = 2; d * d <= n; d++)
        if (n % d == 0) return 0;
    return 1;
}

int main(void) {
    int count = 0;
    for (int n = 0; n < 1000; n++)
        count += is_prime(n);
    return count;
}

$ kqcc primes.c -o primes
$ ./primes; echo $?
168
```

Mistakes are reported with the place they were found:

```console
$ kqcc broken.c
broken.c:3:16: error: use of undeclared variable 'y'
    3 |     return x + y;
      |                ^
```

The output contains nothing but the program. `int main(void) { return 42; }`
becomes a 203-byte file: 176 bytes of ELF headers and these 27 bytes of code.

```asm
xor   %ebp,%ebp       ; program entry: mark the outermost stack frame
call  main
mov   %eax,%edi       ; main's return value becomes the exit status
mov   $231,%eax       ; exit_group
syscall

main:
push  %rbp
mov   %rsp,%rbp
mov   $42,%eax
leave
ret
```

## What works today

- **Types:** 32-bit `int`, signed 8-bit `char` and 64-bit object pointers.
- **Functions** with integer or pointer parameters and results, recursion,
  prototypes and array parameters. `main` takes no arguments and returns `int`.
- **Local and global variables**, block scope and shadowing. Globals start
  at zero unless given a constant value, string or address.
- **Pointers:** `&`, `*`, scaled addition and subtraction, comparisons and
  null pointer constants. Pointer differences are computed as `int`.
- **Arrays** with positive constant bounds, including multidimensional arrays,
  arrays of pointers and pointers to arrays. Indexing uses `a[i]`.
- **Structs** with aligned members, nested structs, self-referential pointers,
  whole-struct assignment, `.` and `->`. Pass a pointer rather than a struct
  to a function. General brace initialisers are not supported yet.
- **Strings and character constants** with simple, octal and hexadecimal
  escapes. Adjacent strings concatenate. `char s[] = "abc";` includes the
  terminating zero; a larger array permits up to 64 MiB of zero padding.
- **Operators:** `+ - * / %`, `<< >>`, `& | ^ ~`, `< <= > >= == !=`,
  `! && ||`, `?:`, the comma operator, `=` and the compound assignments
  such as `+=`, and `++`/`--` before and after a variable.
- **Statements:** `if`/`else`, `while`, `do`/`while`, `for`, `break`,
  `continue`, `return`, blocks.
- **Integer constants** in decimal, hexadecimal (`0x2A`) and octal (`052`), up
  to 2147483647.
- `//` and `/* */` comments.
- Statically linked ELF executables, written directly.

Other differences from C11:

- A parameter list written `()` means no parameters, as `(void)` does. That is
  the C23 rule, and what gcc 15 and later do by default.
- Expressions and statements may nest 10,000 levels deep. `a + b + c` counts
  as two levels.

## Requirements

- x86-64 Linux. kqcc itself and the programs it produces run nowhere else.
- [Rust](https://www.rust-lang.org/tools/install) 1.85 or newer, to build it.
- gcc, GNU `timeout` and `sh`, only to run the test suite.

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

The input and output must be different files. An existing executable is
replaced only after the new one has been written successfully.

## How it works

| Stage | File | What it does |
|-------|------|--------------|
| Lexer | [`src/lexer.rs`](src/lexer.rs) | Splits the source into tokens on demand. A token is a position and a length, so lexing allocates nothing. |
| Parser | [`src/parser.rs`](src/parser.rs), [`src/parser/`](src/parser/) | Recursive descent. Checks names, declarations, conversions and constant expressions as it goes. |
| Types | [`src/types.rs`](src/types.rs) | Tracks object sizes, alignment, array bounds and struct members. |
| Syntax tree | [`src/ast.rs`](src/ast.rs) | The tree of one function, as flat arrays that are reused for the next function. |
| Code generator | [`src/codegen.rs`](src/codegen.rs) | Emits x86-64 machine code from the tree, plus the few instructions that call `main` and exit. |
| ELF writer | [`src/elf.rs`](src/elf.rs) | Lays out executable code and, when needed, a separate writable data segment with zero-filled storage. |
| Diagnostics | [`src/diag.rs`](src/diag.rs) | Turns a byte offset into `file:line:col`, the source line and a caret. |

There is no intermediate representation and no optimiser. A function is
parsed, turned into machine code and forgotten before the next one is read.
Integer results use `eax`, addresses use `rax`, and variables live in memory.

## Testing

```sh
cargo test
```

The tests are C files, and gcc is the reference:

- Every program in [`tests/run`](tests/run) is compiled with both kqcc and gcc.
  The two executables must exit with the same status and print the same output.
- Every program in [`tests/errors`](tests/errors) must be rejected, with the
  message and position named on its first line.

[CONTRIBUTING.md](CONTRIBUTING.md) explains how to add one. It also describes
the scripts in [`tools`](tools), which compare kqcc with gcc on random
programs and check things the test suite cannot see.

## Roadmap

- [x] **1. A running program.** `return 42` becomes a static ELF executable.
- [x] **2. Expressions and control flow.** Arithmetic, local variables, `if`,
      loops, function calls.
- [x] **3. Data.** Pointers, arrays, structs, strings, globals.
- [ ] **4. Preprocessor.** `#include`, `#define` and the rest, up to a hello
      world through the system's `<stdio.h>`. Until kqcc has its own linker,
      this step writes object files and hands them to the system linker.
- [ ] **5. The rest of C11.** The other integer types, unions, bitfields,
      floating point, `switch`, `goto`, variadic functions, function pointers,
      initialisers.
- [ ] **6. Real programs.** Lua, then SQLite.
- [ ] **7. Benchmarks** against `gcc -O0`, `clang -O0` and `tcc`.
- [ ] **8. Built-in linker and parallel compilation.**

There are no speed figures yet. A fair comparison needs real programs, and
kqcc cannot compile those yet.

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
