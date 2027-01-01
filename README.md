# kqcc

[![CI](https://github.com/KaroqDave/CompilerKQ/actions/workflows/ci.yml/badge.svg)](https://github.com/KaroqDave/CompilerKQ/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/platform-x86--64%20Linux-blue)](#requirements)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)

A small, fast C compiler for x86-64 Linux, written in Rust with no dependencies.

kqcc preprocesses C, emits x86-64 machine code and links ELF executables
itself. It compiles independent source files in parallel. Programs that
use the system C library run through the glibc dynamic loader. The aim
is to compile as fast as possible; making the compiled program fast is left to
gcc and clang.

> [!NOTE]
> **[Install v0.2.0](#install-v020)** on x86-64 Linux, or
> [build the current version](#build). kqcc compiles most of C11 and many
> GNU extensions, enough for Git, Redis and CPython. See
> [what works today](#what-works-today) and the
> [known limitations](#known-limitations).

## KQ features

| Feature | Status | How it works |
|---|---|---|
| [**KQ Atoms**](HISTORY.md#identifier-lookup) | Available | Looks up typedefs and enum constants by scope and uses numeric IDs to track macros disabled during expansion. |
| [**KQ Flow**](HISTORY.md#streaming-preprocessing) | Available | Feeds the parser tokens in batches. An early syntax error can stop preprocessing before it reaches the rest of the file. |
| [**KQ Header Tape**](HISTORY.md#shared-header-scanning) | Available | Shares scanned header tokens across source files while each file applies its own macros and conditional directives. |
| [**KQ Ripple**](HISTORY.md#step-59-kq-ripple) | Available | Traces a change in a macro or declaration to the functions rebuilt and the objects that changed. |
| [**KQ Capsule**](HISTORY.md#step-60-kq-capsule) | Available | Reuses a compiled function when its body and dependencies still match, even if other declarations changed. |
| [**KQ Replay**](HISTORY.md#step-79-kq-replay) | Available | Applies the macros and declarations recorded from a shared header in one step when the macros it tests have the same state. |

In the [Redis rebuild test](HISTORY.md#step-66-parsing-after-header-edits),
changing one macro in `server.h` affected 4 of 137 object files.
The compiler skipped 5,905 function bodies, parsed 129 again and
regenerated machine code for seven functions.

## Examples

```console
$ cat hello.c
#include <stdio.h>
#define GREETING "Hello, world!"

int main(void) {
    puts(GREETING);
    return 0;
}
$ kqcc hello.c -o hello
$ ./hello
Hello, world!
```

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

For a self-contained program, `int main(void) { return 42; }`
becomes a 203-byte file: 176 bytes of ELF headers and these 27 bytes of code.

```asm
main:
push  %rbp
mov   %rsp,%rbp
mov   $42,%eax
leave
ret

xor   %ebp,%ebp       ; program entry: mark the outermost stack frame
call  main
mov   %eax,%edi       ; main's return value becomes the exit status
mov   $231,%eax       ; exit_group
syscall
```

## What works today

### The C language

- **Types:** all C11 arithmetic types except complex numbers, including the
  80-bit `long double`, with enums, typedefs, pointers, arrays, structs and
  unions. Plain `char` is signed; `short` is 16 bits, `int` 32, and `long`
  and `long long` 64. Bit-fields, anonymous members, flexible array members
  and passing records by value follow the System V ABI, so kqcc and gcc
  objects can call each other.
- **Enums** use `unsigned int` or `unsigned long` if no value is negative
  and `int` or `long` otherwise. As in gcc 16, the constants have type `int`
  if all values fit and the type of the enum if not. Values that need more
  than 64 bits are errors.
- **Qualifiers:** writing through a `const` lvalue is an error, including
  members of const records and records with a const member.
  Redeclarations, `_Generic`, `typeof` and conditional expressions take
  [const, volatile and restrict](HISTORY.md#step-94-type-qualifiers) into
  account.
- **Arrays** can have runtime bounds, also in parameters. `alloca` works
  next to them.
- **Initialisers:** brace lists, designators, strings, compound literals,
  constant expressions and addresses.
- **Functions:** prototypes, recursion, function pointers, variadic
  functions, `inline`, `_Noreturn` and `__func__`. Unused `static inline`
  functions are left out of the object.
- **Atomics and threads:** `_Atomic`, `<stdatomic.h>`, `_Thread_local` and
  `<threads.h>`.
- **Expressions and statements:** all C11 operators and statements, with
  `_Generic`, `_Alignof` and `_Static_assert`.
- **Preprocessor:** all C11 directives, variadic macros, `#` and `##`,
  trigraphs, `#pragma once` and GNU's `args...` and `, ##__VA_ARGS__`.
- **Strings:** plain, `u8`, `u`, `U` and `L` strings and constants with all
  escapes, UTF-8 text and multi-character constants.

### GNU C extensions

kqcc does not define `__GNUC__`, but accepts
[these extensions](HISTORY.md#step-95-gnu-c-support):

- Statement expressions, `typeof`, `__auto_type`, `a ?: b`, arithmetic on
  `void *`, zero-length arrays at the end of a struct and the alternate
  keyword spellings.
- Computed `goto`, case ranges (`case 1 ... 5:`) and designated ranges
  (`[0 ... 9] = 1`).
- `__thread`, and the `__atomic` and `__sync` builtins on objects of 1 to 8
  bytes.
- Builtins for bit counting, byte swaps, overflow checks, branch hints, type
  selection and unreachable code.
- The attributes `packed` and `aligned`, and those that are only hints.
  Attributes that would change the program, such as `weak`, `section`,
  `constructor` and `cleanup`, are errors.
- `#pragma pack` with an alignment of 1, including `push` and `pop`.
- `asm` only as the empty memory barrier or `"pause"`.

### Building and debugging

- **System headers:** kqcc reads the installed glibc and gcc headers.
  Declarations that need an unsupported type are left out, and using one
  is an error.
- **gcc's command line:** kqcc accepts the
  [options that builds usually pass](#usage) to gcc. Options that need
  different code are errors.
- **[Warnings](#warnings-and-errors)** with gcc's names, and errors that
  mark the offending code and suggest names.
- **Debugging** with [`-g`](HISTORY.md#step-93-line-information-with--g):
  breakpoints, stepping and backtraces work in gdb, whether kqcc or gcc
  links the program.
- **[Linker](#linking-and-outputs):** combines objects, archives and shared
  libraries into an executable without external tools.
- **Parallel builds** of several files, which share scanned headers.
- **[Incremental builds](#incremental-builds)** restore unchanged objects
  and functions. They give the same bytes and messages as clean builds.
- **[Statistics](HISTORY.md#profiling-kqcc)** with `--stats`.

### Tested projects

These build with [their own makefiles](HISTORY.md#step-96-upstream-makefiles)
and no source changes, and pass the same tests as the gcc builds except
for two files of CPython's gdb tests.

| Project | What it needs |
|---|---|
| Git 2.49.0 | `make CC=kqcc`. All 30,746 tests pass. |
| nginx 1.26.2 | `./configure --with-cc=kqcc` |
| curl 8.11.1 | `./configure CC=kqcc --disable-shared` |
| BusyBox 1.37.0 | SHA acceleration and `tc` turned off |
| Redis 7.2.7 | `make CC="kqcc -std=gnu11" CFLAGS=-fno-pic MALLOC=libc` |
| CPython 3.13.1 | [four adjustments](HISTORY.md#step-96-upstream-makefiles) |

[Lua 5.4.8 and SQLite 3.50.4](CONTRIBUTING.md#real-programs) and
[zlib 1.3.1 and bzip2 1.0.8](HISTORY.md#step-73-compression-programs-and-diagnostics)
matched gcc as well.
[10,000 random programs](HISTORY.md#step-97-10000-random-programs) behaved
the same with kqcc, gcc and clang.

### Known limitations

- kqcc does not produce position-independent code, shared libraries or
  static executables that use the C library. It does not read assembly.
- This is not a complete C11 implementation. Complex numbers, `_Alignas`,
  `<tgmath.h>` and parameters declared after the parameter list
  (`int f(a) int a; {}`) are missing. For alignment, use
  `__attribute__((aligned(N)))`.
- 128-bit integers, vector types, `asm` with operands, nested functions and
  empty structs are unsupported GNU extensions.
- On `_Atomic` objects, `*=`, `/=`, `%=`, shifts and compound assignment to
  floating-point or `_Bool` objects are errors, as is loading or storing a
  whole record.
- `#pragma pack` with other alignments and bit-fields in packed records are
  errors. Automatic objects can be aligned to at most 16 bytes.
- An anonymous member cannot start with a qualifier, as in
  `const struct { int a; };`.
- `main` takes no parameters or `(int, char **)`. A third one for the
  environment is an error.
- `#include_next` searches a directory twice if it is both the last
  `-iquote` and the first `-I` directory. A wrapper header there can find
  itself again instead of the next one.
- Conversions that discard a qualifier are accepted without a warning.
- `-g` does not describe types and variables, so gdb cannot print them.
- Functions compiled by kqcc have no unwinding tables. `backtrace`, thread
  cancellation and C++ exceptions cannot pass through them.
- Some projects choose other code without `__GNUC__`.
- A parameter list written `()` means no parameters, as `(void)` does. That is
  the C23 rule, and what gcc 15 and later do by default.
- Expressions and statements may nest 10,000 levels deep. `a + b + c` counts
  as two levels.
- Executables have a fixed address and no stack protector. Avoid using them
  to process untrusted input. Read the [security policy](SECURITY.md) before
  compiling untrusted sources.

## Requirements

- x86-64 Linux. kqcc itself and the programs it produces run nowhere else.
- The prebuilt compiler is static and needs no libraries.
  Building from source needs [Rust](https://www.rust-lang.org/tools/install)
  1.85 or newer.
- System includes use the installed glibc and gcc development headers.
  kqcc looks for compiler headers under `/usr/lib/gcc` and falls back to
  asking gcc for its include directory. Linking uses no external tools.
- Dynamic executables use `/lib64/ld-linux-x86-64.so.2` and the installed
  glibc libraries. Self-contained programs need neither headers nor libc.
- `-lz` uses the installed `libz.so.1`. The tests need glibc 2.34 or
  newer, zlib and glibc resolver development files, gcc, GNU `ar`,
  GNU `timeout` and `sh`.

## Install v0.2.0

Download the archive and checksum from the
[GitHub release](https://github.com/KaroqDave/CompilerKQ/releases/tag/v0.2.0).
Run these commands in a fresh directory. The supplied example works
without development headers.

```sh
base=https://github.com/KaroqDave/CompilerKQ/releases/download/v0.2.0
name=kqcc-v0.2.0-x86_64-linux-gnu
curl -fLO "$base/$name.tar.gz" &&
curl -fLO "$base/$name.tar.gz.sha256" &&
sha256sum --check "$name.tar.gz.sha256" &&
tar -xzf "$name.tar.gz" &&
install -Dm755 "$name/kqcc" "$HOME/.local/bin/kqcc" &&
export PATH="$HOME/.local/bin:$PATH" &&
kqcc --version &&
kqcc "$name/hello.c" -o hello &&
./hello
```

Expect `kqcc 0.2.0` and `Hello from kqcc`. Keep `$HOME/.local/bin`
on your shell's `PATH` for future sessions.

## Build

To build v0.2.0 from source, check out its tag. Without the `git checkout`
line you get the current version.

```sh
git clone https://github.com/KaroqDave/CompilerKQ.git
cd CompilerKQ
git checkout v0.2.0
cargo build --release --locked
```

Set `RUSTFLAGS="-C target-feature=+crt-static"` for a static compiler. It
starts [about 0.2 ms faster](HISTORY.md#step-84-startup-and-allocation)
and needs the static C library, which some distributions package
separately. Programs that it builds still use the shared libc.

The compiler is then at `target/release/kqcc`. To put it on your `PATH`
instead:

```sh
cargo install --path .
```

## Usage

```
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
  -V, --version  show the version
```

kqcc accepts most options that builds pass to gcc. `-O1` to `-O3`, `-Os` and
`-Og` are accepted, but kqcc does not optimise and does not define
`__OPTIMIZE__`. Options that need different code are errors, such as
`-fPIC`, `-pie`, `-shared`, `-static`, `-S` and `-funsigned-char`. If a later
option cancels one, as in `-fPIC -fno-pic`, kqcc accepts both.

`-std` sets `__STDC_VERSION__`. The `gnu` modes also leave `__STRICT_ANSI__`
undefined, define `linux` and `unix`, and turn off trigraphs. The mode does
not restrict the syntax. Without `-std`, kqcc uses `c11`, while gcc uses a
`gnu` mode. Projects that use functions such as `mkstemp` without asking for
them need `-std=gnu11`.

To track headers in a GNU Makefile, compile with `-MMD -MP -c` and put
`-include app.d` in the Makefile. `-MMD` leaves out the installed headers,
`-MD` includes them. `-MQ` escapes spaces, tabs, dollars and hash signs.
`-MT` takes literal Make syntax. File names with newlines, colons or pattern
wildcards cause an error.

Quoted includes search the including file's directory first. Both forms then
search `-I`, `-isystem`, the installed headers and `-idirafter`, in that order. `-E`
prints expanded tokens, including full system declarations, without line
markers. Files are linked in command-line order. Use `-j1` for a serial
build or set a limit such as `-j4` to compile up to four files at once.

```sh
kqcc -j4 -Iinclude main.c helper.c -o program
kqcc -c main.c helper.c
kqcc main.o helper.o -o program
kqcc main.c helper.o -lm -o program
kqcc tests/run/link_zlib.c -lz -o compress
ar rcs libhelper.a helper.o
kqcc main.c libhelper.a -o program
```

With `-c`, each source produces a separate object in the current directory.
Two files with the same output name are an error. With `-E`, results go to
stdout in input order. In either mode, `-o` requires a single input.

### Warnings and errors

Errors show the source line with the offending part marked and, where it
helps, a note or a suggestion. Compilation stops at the first error.

```text
a.c:2:12: error: use of undeclared variable 'cuont'; did you mean 'count'?
    2 |     return cuont;
      |            ^~~~~
```

[Warnings](HISTORY.md#step-91-warnings) have gcc's names and mostly its
wording. `-Wall` enables:

- `-Wunused`: unused variables, constants, functions, labels and values
- `-Wreturn-type`: a function that can end without returning its value
- `-Wparentheses` and `-Wdangling-else`: assignments used as conditions,
  operators whose precedence is easily misread, and ambiguous `else`
- `-Wformat`: arguments that do not match the format of `printf`, `scanf`
  and functions with a `format` attribute
- `-Wpointer-sign`: pointers that differ in the signedness of their target
- `-Wchar-subscripts` and `-Wmain`

`-Wextra` adds empty bodies and, with `-Wall`, unused parameters. Other gcc
warnings that builds often ask for, such as `-Wshadow`, are accepted but
never reported. An unknown `-W<name>` is an error. Installed headers and
their macros are silent. kqcc prefers missing a warning to reporting valid
code.

Messages use colour on a terminal unless `NO_COLOR` is set.
`-fdiagnostics-color` overrides this.

### Incremental builds

Use the same [private cache directory](SECURITY.md#incremental-builds)
across builds. The first invocation populates it. You can delete the
directory between builds to start fresh.

```sh
kqcc --incremental target/kq-cache --stats -j4 main.c helper.c -o program
```

With `-c` or a multi-input link, kqcc checks each C source, the compiler,
options, include searches and headers. A match restores the
object and its warnings. On common local filesystems a header counts as
unchanged if its device, inode, size and modification and change times
all match. kqcc compares a digest of the contents when any of them
differs, when the header changed within two seconds of being read and on
other filesystems. A direct single-source executable skips the
whole-object check. Expanding `__DATE__` or `__TIME__` also rules out
object restoration. The other caches can still help in these cases.
Preprocessing with `-E` bypasses the disk cache. Builds that write
dependencies preprocess again, so that the rule shows the current includes.
With `-g`, whole objects are reused but not single functions.

The directory grows with the number of sources. Add `--cache-limit 2G` to
a build to remove the sources that were used least recently whenever it
writes entries and the directory is too large. Two commands work on a
directory between builds or alongside them:

```sh
kqcc --cache-report target/kq-cache
kqcc --cache-clean target/kq-cache --cache-limit 500M
```

The report shows disk use, how many objects were restored and which
entries no longer help. A cleanup removes entries for deleted sources and
those from other kqcc builds before it applies the limit. Both leave
[files with other names](HISTORY.md#step-82-cache-size) alone.

| What to check in `--stats` | What it counts |
|---|---|
| `objects restored` | Complete objects reused without preprocessing or parsing. Their functions are absent from the function counters. |
| `functions reused` | Functions that reused machine code, including those parsed again. |
| `function bodies skipped` | Reused functions whose bodies also skipped parsing. |
| `capsules reused` | Skipped bodies that survived independent declaration changes. |
| `headers replayed` | Headers replayed in full or up to a line that needs normal processing, within the same multi-file invocation. |

On an object miss, kqcc checks declarations, references and body input before skipping a
function. A body that defines static locals or declares external symbols
still needs parsing. A change to a line number in a function with
unchanged literal data can leave later functions reusable. If the resolved tree and calling convention match,
kqcc can reuse its machine code and bind references to current symbols.

### Tracing an edit

From the repository root after `cargo build --release`, run this example
to change a macro without editing the test fixture. Use `--ripple` on
both builds to capture the baseline and compare it with the edit.

```sh
work=$(mktemp -d)
cc=target/release/kqcc
cp tests/run/ripple.c "$work/input.c"
"$cc" --incremental "$work/cache" --ripple -c "$work/input.c" -o "$work/input.o"
sed -i 's/SCALE 3/SCALE 4/' "$work/input.c"
"$cc" --incremental "$work/cache" --ripple -c "$work/input.c" -o "$work/input.o"
"$cc" -c "$work/input.c" -o "$work/clean.o"
cmp "$work/input.o" "$work/clean.o"
```

Ripple writes its report to stderr and requires `--incremental` with
compilation enabled. The second report includes `macro SCALE -> [value]` and
`output=changed parsed=[value] generated=[value]`. The macro line
identifies a possible dependency. The two lists show actual parser and
code generator work. The `output` field compares the bytes with the
last traced build.
A successful `cmp` prints nothing. The example leaves its files in
`$work`.

For a predicted object hit, add `--verify-objects --stats` to the
incremental command to recompile and compare the object and warnings.
Check `whole-object mismatches` in the report. Verification keeps
the function and header caches enabled. Omit `--incremental` for
a fully clean comparison.

### Linking and outputs

Pass ordinary GNU `ar` archives by path, after the files that use them.
At each `.a` argument, kqcc extracts members that define unresolved
symbols, including `main`. It keeps searching that archive for dependencies
of those members. If a later input needs another member, repeat the archive
on the command line, as in `kqcc main.o first.a second.a first.a`.
For circular references, `kqcc main.o --start-group first.a second.a --end-group`
searches the group until no new members are needed. Groups cannot nest.
With no archive index, kqcc reads each member's ELF symbol table.

`-l<name>` searches the `-L` directories and then the system directories for
`lib<name>.so` or `lib<name>.a`. Use `-Wl,-rpath,<dir>` if a library is in
another directory at run time. Symbols that a library also defines or uses
are exported, so a program can replace `malloc`. `-rdynamic` exports all
symbols, for example for plugins. kqcc does not check whether the shared
libraries themselves miss symbols.

The linker accepts kqcc objects and ordinary x86-64 gcc objects, including
their thread-local storage and debugging information. Executables have
section headers, so `strip` and `objdump` work on them. Common linker
options work through `-Wl`, including `--as-needed`, `--whole-archive`,
`-Bstatic` and `-Map`. Unknown ones are errors. Weak definitions,
constructor sections, thin archives and objects for link-time optimisation
are unsupported. For these, compile with `-c` and use a system linker, such
as `gcc -no-pie main.o helper.o -o program`.

Command-line arguments, including file paths, must be valid UTF-8.
The exit status is 0 on success, 1 for compilation, linking or file errors,
and 2 when the command line is wrong.

Outputs and cache writes must be different files from all inputs, including
headers read during preprocessing. An existing executable is
replaced only after the new one has been written successfully.

## How it works

The [driver](src/main.rs) uses [Linux stack and file operations](src/linux.rs)
to start compilation and stage atomic output replacements.

| Stage | File | What it does |
|-------|------|--------------|
| Preprocessor | [`src/preprocess.rs`](src/preprocess.rs), [`src/preprocess/`](src/preprocess/) | Expands macros and includes on demand, retaining original source locations. Writes text for `-E`. |
| Header cache | [`src/preprocess/tape.rs`](src/preprocess/tape.rs), [`replay.rs`](src/preprocess/tape/replay.rs) | Shares header tokens and eligible declarations between workers. |
| Lexer | [`src/lexer.rs`](src/lexer.rs), [`src/scan.rs`](src/scan.rs) | Pulls batches of expanded tokens or scans source bytes directly when preprocessing is unnecessary. Shares byte searches with the preprocessor. |
| Parser | [`src/parser.rs`](src/parser.rs), [`src/parser/`](src/parser/) | Recursive descent. Checks names, declarations, conversions and constant expressions as it goes. |
| Extended constants | [`src/extended.rs`](src/extended.rs), [`literal.rs`](src/extended/literal.rs) | Rounds literals and evaluates constant expressions in x87 precision. |
| Types | [`src/types.rs`](src/types.rs) | Tracks object sizes, alignment, array bounds and struct members. |
| Syntax tree | [`src/ast.rs`](src/ast.rs) | The tree of one function, as flat arrays that are reused for the next function. |
| Code generator | [`src/codegen.rs`](src/codegen.rs) | Emits x86-64 machine code from the tree, plus the few instructions that call `main` and exit. |
| Debugging information | [`src/dwarf.rs`](src/dwarf.rs), [`src/linker/debug.rs`](src/linker/debug.rs) | Writes line tables for `-g`. Joins the debug sections of all inputs and adds section headers and symbols to executables. |
| Options | [`src/options.rs`](src/options.rs), [`src/options/`](src/options/) | Reads the command line in gcc's syntax. |
| Dependency tracing | [`src/ripple.rs`](src/ripple.rs) | Tracks changes to expanded tokens, declarations and bodies and compares output bytes. |
| Make dependencies | [`src/dependencies.rs`](src/dependencies.rs) | Writes rules for the headers requested with `-MMD` and similar options. |
| Function cache | [`src/codegen/cache.rs`](src/codegen/cache.rs) | Checks function inputs or resolved trees and restores code and references. |
| ELF writer | [`src/elf.rs`](src/elf.rs) | Lays out executable code and, when needed, a separate writable data segment with zero-filled storage. |
| Whole-object validation | [`src/preprocess/validation.rs`](src/preprocess/validation.rs) | Repeats include searches, checks input bytes and restores the object and warnings. |
| Object writer | [`src/object.rs`](src/object.rs) | Emits ELF sections, symbols and relocations. |
| Linker | [`src/linker.rs`](src/linker.rs), [`src/linker/`](src/linker/) | Reads ELF objects, extracts archive members on demand, resolves references and prepares dynamic imports. |
| Diagnostics | [`src/diag.rs`](src/diag.rs), [`report.rs`](src/preprocess/report.rs), [`explain.rs`](src/parser/explain.rs) | Shows errors with the marked source line, notes, suggestions and colour. |
| Warnings | [`src/warnings.rs`](src/warnings.rs), [`lints.rs`](src/parser/lints.rs), [`flow.rs`](src/parser/flow.rs), [`format.rs`](src/parser/format.rs), [`warn.rs`](src/preprocess/warn.rs) | Reads the warning options and looks for suspicious code while parsing. |

There is no intermediate representation and no optimiser. Most functions are
parsed, turned into machine code and forgotten before the next one is read.
Plain `inline` bodies wait until the end of the file because a later
declaration can make the definition external.
Most scalar expressions use `rax` for their bits. Operations on `float`
and `double` use SSE2. The [x87 generator](src/codegen/x87.rs) keeps
`long double` values in `xmm0` between operations so nested expressions
and calls cannot exhaust the eight x87 registers.

Arguments and results follow the System V AMD64 calling convention.
`long double` arguments go on the stack and results use `st(0)`.
For records up to 16 bytes, each eight-byte part can use an integer or
vector register. If any required register is unavailable, the entire
argument goes on the stack. For results classified as memory, the
caller passes the address of a buffer in `rdi`.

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

## Compilation benchmarks

These results measure how long each compiler took to build the programs.
Each report identifies the revision tested.

Two runs of v0.2.0 on a Ryzen 9 9950X3D under WSL2 gave these median
times in milliseconds, with one process per source and caching off. Each
cell has both runs.

| Input | kqcc | tcc | gcc -O0 | clang -O0 |
|---|---:|---:|---:|---:|
| [Return 42](tests/run/return_42.c) | 0.74, 0.60 | 0.97, 1.02 | 7.3, 8.1 | 16.1, 16.5 |
| [stdio.h and output](tests/run/stdio.c) | 1.78, 1.61 | 1.68, 1.68 | 9.2, 10.1 | 18.2, 18.3 |
| 3,000 generated functions | 96.0, 96.0 | 100.3, 98.4 | 8667, 8275 | 2662, 2432 |
| Lua 5.4.8, 34 files | 169.8, 168.1 | 115.9, 114.7 | 1104, 1071 | 1022, 1003 |
| SQLite 3.50.4, engine and shell | 115.4, 115.2 | 65.4, 65.8 | 2409, 2401 | 920, 914 |

On Git, Redis and BusyBox, unchanged builds with `--incremental` took
84–88% less time than clean builds, and builds after an edit of one
source 82–87% less. After an edit of a shared header, Git took 4%
and BusyBox 5–7% longer than a clean build, and Redis 18–20% less.
[Step 99](HISTORY.md#step-99-performance-review) has the details and
[TODO.md](TODO.md#open-performance-goals) the goals that were missed.

### Earlier serial benchmarks

The table below records the step 49 baseline on a different machine.

Median wall time in **milliseconds** for a serial build from C source to
object files, with one process per source and incremental caching off.
Each compiler had one warm-up and eight timed runs. The timer includes
process startup and preprocessing. Linking and checking the resulting
programs happen afterwards.

| Input | kqcc | gcc -O0 | clang -O0 | tcc |
|-------|-----:|--------:|----------:|----:|
| [Return 42](tests/run/return_42.c) | 0.380 | 4.845 | 6.079 | 0.481 |
| [stdio.h and output](tests/run/stdio.c) | 1.412 | 6.122 | 7.154 | 0.923 |
| 3,000 generated functions, one file | 102.885 | 5994.817 | 1301.087 | 105.701 |
| Lua 5.4.8, 34 files | 170.249 | 765.826 | 456.284 | 72.082 |
| SQLite 3.50.4, engine and shell | 107.737 | 1883.303 | 496.144 | 52.080 |

On this machine kqcc beat gcc and clang on all five inputs. It beat
tcc on Return 42 and the generated program, one short of the
[three-input goal](HISTORY.md#compilation-speed-and-c-compatibility).
The closest loss was [stdio](tests/run/stdio.c) at 1.412 ms versus
0.923 ms. Matching tcc would require cutting that time by 34.6%.

This run used logical CPU 4 on an AMD Ryzen 9 9950X3D running Linux
7.3.8-1-cachyos, Python 3.14.10, the step 49 build of kqcc 0.1.0 compiled with
`cargo build --release` (rustc 1.100.1), gcc 16.2.1, clang 23.1.7 and
tcc 0.9.28rc (2026-01-17).
gcc and clang used `-std=c11 -O0`. The three reference compilers used
`-w` to suppress warnings on the generated expressions and other inputs.
[Reproduce the measurements](CONTRIBUTING.md#compilation-benchmarks) or see
the [step 49 ranges and rebuilds](HISTORY.md#step-49-measurements).

The [step 50 rerun](HISTORY.md#step-50-measurements) on a shared
EPYC VM put kqcc ahead of tcc on the generated program and ahead of
gcc and clang on all five inputs. The machines and compiler versions
differ, so compare compilers within each run.

In [step 53](HISTORY.md#step-53-benchmarks) on the same VM, kqcc
beat tcc on Return 42 and the generated program. The closest loss was
stdio at 4.509 ms against 3.817 ms. The generated program changed
places with tcc between runs.

Use `tools/benchmark.py --extended` to measure startup, repeated system
headers, macro expansion and native multi-file builds separately.

## Roadmap

Steps 1–100 are done and v0.2.0 is released. [ROADMAP.md](ROADMAP.md)
lists what is not planned. [HISTORY.md](HISTORY.md)
has the completed steps with their measurements.

## Contributing

Bug reports and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md)
for how to build, test and submit a change, and [SECURITY.md](SECURITY.md) for
reporting a vulnerability.

## License

[MIT](LICENSE)
