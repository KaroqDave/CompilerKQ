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
> **[Install v0.1.0](#install-v010)** on x86-64 Linux. This first
> release supports a subset of C11 including floating point, callbacks,
> variadic functions and aggregate
> initialisers. Only system declarations using supported types are available.
> See [what works today](#what-works-today) and the [roadmap](#roadmap).

## KQ features

| Feature | Status | How it works |
|---|---|---|
| [**KQ Atoms**](CONTRIBUTING.md#identifier-lookup) | Available | Looks up typedefs and enum constants by scope and uses numeric IDs to track macros disabled during expansion. |
| [**KQ Flow**](CONTRIBUTING.md#streaming-preprocessing) | Available | Feeds the parser tokens in batches. An early syntax error can stop preprocessing before it reaches the rest of the file. |
| [**KQ Header Tape**](CONTRIBUTING.md#shared-header-scanning) | Available | Shares scanned header tokens across source files while each file applies its own macros and conditional directives. |
| [**KQ Ripple**](CONTRIBUTING.md#step-59-kq-ripple) | Available | Traces a change in a macro or declaration to the functions rebuilt and the objects that changed. |
| [**KQ Capsule**](CONTRIBUTING.md#step-60-kq-capsule) | Available | Reuses a compiled function when its body and dependencies still match, even if several unrelated declarations changed. |
| [**KQ Replay**](CONTRIBUTING.md#step-61-kq-replay) | Available | Replays numeric macros and simple typedefs from eligible shared user headers in a multi-file build. |

In the [Redis rebuild test](CONTRIBUTING.md#step-66-parsing-after-header-edits),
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

- **Types:** `_Bool`, signed and unsigned integers from `char` to `long long`,
  `float`, `double`, `long double`, `void`, enums, typedefs and 64-bit pointers. Plain `char`
  is signed; `short` is 16 bits, `int` 32, and `long` and `long long` 64.
  [Integer expressions](CONTRIBUTING.md#step-70-integer-expressions)
  have shorter parsing and emission paths for common `int` operations.
  The [serial comparison](CONTRIBUTING.md#step-71-serial-verification)
  covers these operations in a 3,000-function program.
  Enum objects use `unsigned int` or `unsigned long` for nonnegative ranges
  and `int` or `long` for ranges that include negative values. As in gcc 16,
  the constants have type `int` if all values fit. Otherwise they take the
  enum's type at the closing brace. kqcc rejects ranges and implicit
  increments that require integers wider than 64 bits. BusyBox's
  `1 << 31` evaluates to `-2147483648` and glibc's `EPOLLET` to `2147483648u`.
  Typedefs and enumerators share a
  [scoped name index](CONTRIBUTING.md#identifier-lookup) that restores
  shadowed declarations when a block ends.
- **Extended precision** uses the x86-64 80-bit format with a 64-bit
  significand. A `long double` occupies 16 bytes with 16-byte alignment.
  Decimal and hexadecimal floating literals with an `L` or `l` suffix
  round directly to this format. Arithmetic, conversions, initialisers
  and [variadic arguments](tests/run/long_double_varargs.c) retain the
  extra precision.
- **Atomic counters** on naturally aligned 32-bit and 64-bit integers.
  kqcc supports the GNU builtins `__atomic_load_n`, `__atomic_store_n`,
  `__atomic_fetch_add`, `__atomic_add_fetch`, `__atomic_sub_fetch` and
  `__atomic_compare_exchange_n` with a constant weak flag.
  The memory order must be a constant equal to `__ATOMIC_RELAXED` or
  `__ATOMIC_SEQ_CST`. [Threaded tests](tests/run/atomic_threads.c) check
  concurrent updates and the values they return.
- **Functions** with scalar or record parameters, scalar, record or `void`
  results, recursion, prototypes, array parameters, function pointers and
  variadic definitions using `<stdarg.h>`. A parameter declaration can
  start with `register`. `__func__` names the current
  function. `_Noreturn` declares that a function never returns to its caller.
  kqcc accepts this promise without checking the function body.
  `main` takes no arguments or `(int, char **)`.
  For a plain `inline` definition in a header, supply an `extern inline`
  declaration in one source file. `static inline` functions stay local.
- **Local and global variables**, block scope, shadowing and `static` storage.
  Initialisers include brace lists, array and member designators, nested
  aggregates, strings, constant expressions and addresses. Omitted elements
  start at zero. Compound literals can create unnamed objects.
- **Pointers:** `&`, `*`, scaled addition and subtraction, comparisons and
  null pointer constants. Pointer differences have type `long`.
- **Arrays** with fixed bounds or positive runtime bounds, including
  multidimensional arrays, arrays of pointers and pointers to arrays.
  [Variable-length arrays](tests/run/vla_matrix.c) use automatic storage
  and cannot have initialisers. Each declaration evaluates its bounds
  once. Indexing, pointer arithmetic and `sizeof` use the saved sizes.
  Function parameters can use bounds from earlier parameters.
  `alloca` and `__builtin_alloca` reserve 16-byte aligned storage until
  return. This also keeps any earlier VLA storage above it on the stack.
  An array declaration can end in `__attribute__((aligned(N)))` with
  `N` equal to 1, 2, 4, 8 or 16. Raising the storage alignment above
  the usual value also works on external and tentative declarations.
  Alignment expressions can use `sizeof` and `__alignof__(type)`.
  The last member of a struct with a preceding member can also have a
  zero bound, as in Linux's `struct sysinfo`. It keeps its element
  alignment and has size zero. Its elements need extra storage.
- **Structs and unions** with aligned members, bit-fields, anonymous and
  nested records, flexible array members, self-referential pointers,
  whole-object assignment, `.` and `->`. Functions can take and return
  fixed-size records by value, including records with floating-point
  fields. Variadic functions can read them with `va_arg`. Pass records
  containing flexible array members by pointer. Static objects can
  initialize their final flexible member without changing `sizeof`.
  Members can specify `packed` or `aligned` individually. Scalar and record
  objects also accept `aligned` through 16 bytes.
  A record definition without bit-fields can use `__attribute__((packed))`
  before its tag or after its closing brace. Packed records have byte
  alignment and no padding between struct members. This gives glibc's
  [`struct epoll_event`](tests/run/epoll_wait.c) a 12-byte stride with
  `data` at offset 4. Record definitions accept power-of-two alignments
  through 64 bytes. Above 16, use static storage and pass by pointer.
- **Strings and character constants** with simple, octal and hexadecimal
  escapes. Ordinary and `u8` strings accept UTF-8 text and `\u` and `\U`
  escapes. Adjacent strings concatenate. Ordinary character constants must fit
  in one byte. `L` character constants accept a Unicode scalar or an
  integer escape. `char s[] = "abc";` includes the terminating zero.
  A larger array permits up to 64 MiB of zero padding.
- **Operators:** `+ - * / %`, `<< >>`, `& | ^ ~`, `< <= > >= == !=`,
  `! && ||`, `?:`, the comma operator, `=` and the compound assignments
  such as `+=`, `++`/`--`, casts, `sizeof`, `_Alignof` and `_Generic`.
- **Statements:** `if`/`else`, `while`, `do`/`while`, `for`, `switch` with
  `case` and `default`, `break`, `continue`, `goto`, labels, `return`, blocks.
  GNU statement expressions support declarations, assignments, `if`
  and a final non-bit-field integer expression. `typeof` accepts types
  and unevaluated expressions without variable bounds. In `a ?: b`,
  kqcc evaluates `a` once. Void functions can return a void expression.
  Arithmetic on `void *` counts bytes. Function pointers can convert
  to and from `void *`.
  The only inline assembly supported is the empty compiler barrier
  `asm volatile ("" ::: "memory");`.
- [`__builtin_clzl`](tests/run/builtin_clzl.c) counts leading zeros in a
  nonzero `unsigned long` and returns an `int`. It also works in constant
  expressions. `__builtin_clzll` handles `unsigned long long`.
- **Constants:** decimal, hex and octal integers with `U`, `L` and `LL`
  suffixes, decimal and hex floating constants, and `_Static_assert`.
- Byte swaps through `<byteswap.h>` and the 16-, 32- and 64-bit GNU
  builtins. System headers can supply `__signed__` types, prototypes
  without `extern` and initialized arrays such as `prioritynames`.
- `//` and `/* */` comments.
- **Lexical scanning** uses [SSE2](CONTRIBUTING.md#lexical-scanning) to
  check whether a file needs preprocessing and to find line endings and
  comment delimiters. It runs on baseline x86-64.
- **Parsing** distinguishes casts from grouped expressions in one pass,
  reuses storage for nested declarators and looks up function types by
  signature. [Parser measurements](CONTRIBUTING.md#faster-parsing) compare
  build times and allocation counts.
- **Code generation** handles integer literals directly in binary expressions
  and writes common instructions in a single buffer append.
  [Measurements](CONTRIBUTING.md#code-generation-fast-paths) compare emission
  time and total build time.
- **Preprocessing:** quoted and angle-bracket includes, `#pragma once`,
  `#define`, `#undef`, object-like, function-like and variadic macros
  (including omitted arguments, GNU `args...` and `, ##__VA_ARGS__`),
  `#` and `##`, conditional groups, `defined`, `#error`, `#warning`, `#line`, line
  continuations, C11 trigraphs, `__FILE__`, `__LINE__`, `__DATE__` and `__TIME__`.
  Both `__linux` and `__linux__` expand to 1. `__restrict` expands to `restrict`.
  Installed headers can replace fallback macros. User redefinitions
  must agree. BusyBox and glibc can use different parameter names for their empty
  single-parameter `__attribute__` macros. With these fallbacks kqcc ignores
  known hints such as `unused` and `format`. It preserves layout attributes
  in `-E` output and checks array alignment and record packing. kqcc rejects
  unsupported attributes in user code and skips affected system declarations.
  Within one translation unit, kqcc [reuses successful angle-bracket
  searches](CONTRIBUTING.md#step-69-system-header-processing) and
  [reuses header text](CONTRIBUTING.md#step-52-header-processing)
  by resolved path. Each inclusion applies the current macros. A matching
  `#ifndef`, `#define` and `#endif` lets kqcc skip the header entirely
  while the guard macro remains defined. The
  [scanner](CONTRIBUTING.md#step-53-benchmarks) skips copying ordinary
  comment-only lines and keeps source locations for code after comments.
  When one invocation processes several C files, they share scanned header
  tokens. Each file evaluates directives and expands macros independently.
  The parser requests tokens in batches. Macro expansion and inclusion
  stop when parsing fails, so later directives may go unread. Use `-E`
  to preprocess the entire input without parsing it.
- **External declarations and calls:** `extern` objects and functions,
  including mixed integer, pointer, floating-point and record arguments.
  The tests call between gcc and kqcc in both directions.
- **System headers:** kqcc reads the installed headers and imports external
  declarations, typedefs, records and enums it can represent. This includes
  glibc's `FILE` pointers, `jmp_buf`, `struct tm`, character classification
  macros and signal handlers. With `_FILE_OFFSET_BITS=64`, calls to
  `readdir` and `getrlimit` use `struct dirent` and `struct rlimit` while
  linking to `readdir64` and `getrlimit64`. Declarations needing unsupported
  types are unavailable. This is not general libc support.
  [Release tuning and header measurements](CONTRIBUTING.md#release-tuning)
  cover the cost of importing these declarations.
- **Real programs** tested against gcc include the Lua 5.4.8 interpreter and
  bytecode compiler and the SQLite 3.50.4 engine and shell.
  [Build and compare them locally](CONTRIBUTING.md#real-programs).
  The [compression checks](CONTRIBUTING.md#step-73-compression-programs-and-diagnostics)
  cover the zlib 1.3.1 example and all three bzip2 1.0.8 samples.
  kqcc compiled all 406 target C files for Git 2.49.0 and linked the
  executable with its built-in linker and `-lz`. Repository operations
  matched gcc, including packing and reading back a tree and blob.
  kqcc compiles all 93 Redis server files and 44 bundled library files.
  kqcc links the server with its own linker. Threaded I/O, Lua scripts,
  commands and four database reloads matched gcc over a private Unix socket.
  kqcc compiles all 571 BusyBox C files and links the executable.
  All 402 applet names matched gcc. Tests compared exit status, output,
  diagnostics and files extracted from compressed archives.
  [Build results](CONTRIBUTING.md#git-redis-and-busybox).
- [Compilation benchmarks](#compilation-benchmarks) compare kqcc with
  gcc, clang and tcc on small files, generated C, Lua and SQLite.
  [Faster preprocessing](CONTRIBUTING.md#faster-clean-builds) cuts clean
  build times for stdio, Lua and SQLite.
- [Compilation statistics](CONTRIBUTING.md#profiling-kqcc) with `--stats`:
  stage timings, token and macro counts, allocations and peak resident memory.
  The [stdio profile](CONTRIBUTING.md#step-51-profiles) separates directive
  handling from header lookup, reads and macro expansion.
- **[v0.1.0](https://github.com/KaroqDave/CompilerKQ/releases/tag/v0.1.0)**
  includes the compiler, licence, sample, documentation and build information.
  The [packaging script](CONTRIBUTING.md#step-74-tagged-release-builds)
  tests the archive on Debian 12 and 13.
- **[Makefile support](CONTRIBUTING.md#step-72-makefile-compatibility)**
  for compiling single sources with `-MMD` and user-header dependencies.
  The Lua Makefile builds with adjusted compiler and linker flags.
- **Parallel compilation** of independent source files with a shared job
  limit. Each file has its own preprocessor, parser and code generator.
  A [single input](CONTRIBUTING.md#step-68-startup-and-output-replacement)
  can use the main thread when the stack limit permits it.
  [KQ Replay](CONTRIBUTING.md#step-61-kq-replay) reuses simple typedefs
  and numeric macro definitions from small shared user headers when
  their inputs match. It also recognises [guarded headers](CONTRIBUTING.md#step-65-guarded-and-nested-headers)
  and resolves nested includes again after restoring an opening guard.
- **Incremental compilation** with `--incremental <dir>`. Reuse scanned
  system headers across builds and skip parsing unchanged function bodies
  when their dependencies match. Restore [string literals](CONTRIBUTING.md#step-66-parsing-after-header-edits)
  at their original offsets. For bodies parsed again, reuse machine
  code when the resolved trees match. `--stats` reports all three counts,
  time spent validating inputs and reasons for cache misses. The
  [incremental build guide](#incremental-builds) explains how to
  check reuse and compare the output with a clean build.
  [KQ Capsule](CONTRIBUTING.md#step-60-kq-capsule) can skip bodies
  across [multiple changes](CONTRIBUTING.md#step-64-multiple-declaration-edits)
  to unrelated scalar declarations, typedefs and prototypes.
  Add [`--ripple`](CONTRIBUTING.md#step-59-kq-ripple) to both builds
  to trace dependencies, see which functions needed parsing or new code
  and check whether each output changed.
  After a header edit, kqcc [reuses header reads](CONTRIBUTING.md#step-57-header-edits)
  from the failed object check.
  On a [whole-object hit](CONTRIBUTING.md#step-56-object-restoration),
  kqcc skips compilation, restores the object and replays its warnings.
  Object records [share identical headers](CONTRIBUTING.md#step-63-shared-header-contents)
  of 4 KiB or more. Each check still compares the current bytes.
  In [tests on Git, Redis and BusyBox](CONTRIBUTING.md#step-50-measurements),
  each object matched a clean build byte for byte, including after edits.
  In [two isolated runs](CONTRIBUTING.md#step-67-incremental-verification),
  all three projects met the unchanged and single-source targets twice.
  Only Redis met the shared-header limit twice.
- **Built-in linker** for x86-64 ELF objects and static archives. Combine
  C sources, object files and `.a` archives into a static executable or
  import functions and data from glibc, libdl (`-ldl`), libm (`-lm`), libresolv (`-lresolv`)
  and zlib (`-lz`). Use `-c` to keep the relocatable objects.

### Known limitations

- This is not a conforming C11 implementation. In particular, complex
  numbers, `_Atomic` and thread-local storage
  are unsupported. Type qualifiers are accepted but not enforced.
- Layout pragmas such as `#pragma pack` are rejected.
- A parameter list written `()` means no parameters, as `(void)` does. That is
  the C23 rule, and what gcc 15 and later do by default.
- Expressions and statements may nest 10,000 levels deep. `a + b + c` counts
  as two levels.
- The built-in linker produces fixed-address executables without stack
  protectors. Avoid using them to process untrusted input. Read the
  [security policy](SECURITY.md) before compiling untrusted sources.

## Requirements

- x86-64 Linux. kqcc itself and the programs it produces run nowhere else.
- The prebuilt compiler needs glibc 2.34 or newer and `libgcc_s.so.1`.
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

## Install v0.1.0

Download the archive and checksum from the
[GitHub release](https://github.com/KaroqDave/CompilerKQ/releases/tag/v0.1.0).
Run these commands in a fresh directory. The supplied example works
without development headers.

```sh
base=https://github.com/KaroqDave/CompilerKQ/releases/download/v0.1.0
name=kqcc-v0.1.0-x86_64-linux-gnu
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

Expect `kqcc 0.1.0` and `Hello from kqcc`. Keep `$HOME/.local/bin`
on your shell's `PATH` for future sessions.

## Build

To build the same release from source, check out its tag.

```sh
git clone https://github.com/KaroqDave/CompilerKQ.git
cd CompilerKQ
git checkout v0.1.0
cargo build --release --locked
```

The compiler is then at `target/release/kqcc`. To put it on your `PATH`
instead:

```sh
cargo install --path .
```

## Usage

```
usage: kqcc [options] <file.c|file.o|file.a> ...

options:
  -o <output>    write to <output> (default: a.out, <file>.o or stdout)
  -E             preprocess only
  -c             write a relocatable ELF object without linking
  -O0 -std=c11   select the default unoptimised C11 subset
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
  --incremental <dir>  reuse objects, system headers and functions
  --ripple       trace incremental dependencies and output changes
  --verify-objects  recompile and verify whole-object matches
  --stats        report compilation times and counters on stderr
  -h, --help     show this help
  -V, --version  show the version
```

Use `kqcc -std=c11 -O0 -MMD -MP -c src/app.c -o app.o` and put
`-include app.d` in a GNU Makefile. Dependency output requires one
source and `-c`. It includes user headers in first-seen order and
omits installed system headers. `-MQ` escapes spaces, tabs, dollars and
hash signs. `-MT` takes literal Make syntax. Unsupported filename
characters, including newlines, colons and pattern wildcards, cause
an error. Dependency builds preprocess again even with `--incremental`
so the rule reflects the current includes.

`-O0` and `-std=c11` select kqcc's usual C11 subset. Other optimisation
levels, warning groups like `-Wall`, debugging flags like `-g` and
`-Wl,-E` are unsupported. `-pthread` defines `_REENTRANT` and uses the
thread functions in glibc 2.34 or newer. `-ldl` selects `libdl.so.2`.

Quoted includes search the including file's directory first. Both forms then
search `-I` directories in order, followed by the installed headers. `-E`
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

### Incremental builds

Use the same [private cache directory](SECURITY.md#incremental-builds)
across builds. The first invocation populates it. You can delete the
directory between builds to start fresh. This also reclaims old
header copies left behind by edits.

```sh
kqcc --incremental target/kq-cache --stats -j4 main.c helper.c -o program
```

With `-c` or a multi-input link, kqcc checks each C source, the compiler,
options, include searches and header contents. A match restores the
object and its warnings. A direct single-source executable skips the
whole-object check. Expanding `__DATE__` or `__TIME__` also rules out
object restoration. The other caches can still help in these cases.
Preprocessing with `-E` bypasses the disk cache.

| What to check in `--stats` | What it counts |
|---|---|
| `objects restored` | Complete objects reused without preprocessing or parsing. Their functions are absent from the function counters. |
| `functions reused` | Functions that reused machine code, including those parsed again. |
| `function bodies skipped` | Reused functions whose bodies also skipped parsing. |
| `capsules reused` | Skipped bodies that survived independent declaration changes. |
| `headers replayed` | Full header replays and opening guards replayed before nested includes in the same multi-file invocation. |

On an object miss, kqcc can reuse scanned system headers from disk.
It checks declarations, references and body input before skipping a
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

The linker accepts kqcc objects and ordinary x86-64 gcc objects with
supported sections and relocations. It resolves local and global symbols,
direct calls, address constants and GOT-relative references. Thin archives,
arbitrary shared libraries, weak definitions, TLS and constructor sections
are unsupported. For these, compile with `-c` and use a system linker such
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
| Header cache | [`src/preprocess/tape.rs`](src/preprocess/tape.rs), [`disk.rs`](src/preprocess/tape/disk.rs), [`replay.rs`](src/preprocess/tape/replay.rs) | Shares header tokens and eligible declarations between workers and saves system headers for incremental builds. |
| Lexer | [`src/lexer.rs`](src/lexer.rs), [`src/scan.rs`](src/scan.rs) | Pulls batches of expanded tokens or scans source bytes directly when preprocessing is unnecessary. Shares byte searches with the preprocessor. |
| Parser | [`src/parser.rs`](src/parser.rs), [`src/parser/`](src/parser/) | Recursive descent. Checks names, declarations, conversions and constant expressions as it goes. |
| Extended constants | [`src/extended.rs`](src/extended.rs), [`literal.rs`](src/extended/literal.rs) | Rounds literals and evaluates constant expressions in x87 precision. |
| Types | [`src/types.rs`](src/types.rs) | Tracks object sizes, alignment, array bounds and struct members. |
| Syntax tree | [`src/ast.rs`](src/ast.rs) | The tree of one function, as flat arrays that are reused for the next function. |
| Code generator | [`src/codegen.rs`](src/codegen.rs) | Emits x86-64 machine code from the tree, plus the few instructions that call `main` and exit. |
| Dependency tracing | [`src/ripple.rs`](src/ripple.rs) | Tracks changes to expanded tokens, declarations and bodies and compares output bytes. |
| Make dependencies | [`src/dependencies.rs`](src/dependencies.rs) | Writes rules for the source and user headers requested with `-MMD`. |
| Function cache | [`src/codegen/cache.rs`](src/codegen/cache.rs) | Checks function inputs or resolved trees and restores code and references. |
| ELF writer | [`src/elf.rs`](src/elf.rs) | Lays out executable code and, when needed, a separate writable data segment with zero-filled storage. |
| Whole-object validation | [`src/preprocess/validation.rs`](src/preprocess/validation.rs) | Repeats include searches, checks input bytes and restores the object and warnings. |
| Object writer | [`src/object.rs`](src/object.rs) | Emits ELF sections, symbols and relocations. |
| Linker | [`src/linker.rs`](src/linker.rs), [`src/linker/`](src/linker/) | Reads ELF objects, extracts archive members on demand, resolves references and prepares dynamic imports. |
| Diagnostics | [`src/diag.rs`](src/diag.rs) | Turns a byte offset into `file:line:col`, the source line and a caret. |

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

The [step 71 comparison](CONTRIBUTING.md#step-71-serial-verification)
repeated five serial builds on a shared EPYC VM. kqcc beat gcc and
clang at `-O0` on every input both times. It beat tcc on Return 42
twice and on the generated program once. Only one of the three
targeted repeat wins was achieved.

In the [step 67 rebuilds](CONTRIBUTING.md#step-67-incremental-verification),
unchanged builds took 75–79% less time than clean builds on Git, Redis
and BusyBox. Single-source edits saved 71–79%. Only Redis met the
shared-header target in both runs. See the [remaining goals](TODO.md#open-performance-goals)
and [step 62 baselines](CONTRIBUTING.md#step-62-reproducible-baselines).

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
[three-input goal](#compilation-speed-and-c-compatibility).
The closest loss was [stdio](tests/run/stdio.c) at 1.412 ms versus
0.923 ms. Matching tcc would require cutting that time by 34.6%.

This run used logical CPU 4 on an AMD Ryzen 9 9950X3D running Linux
7.3.8-1-cachyos, Python 3.14.10, the step 49 build of kqcc 0.1.0 compiled with
`cargo build --release` (rustc 1.100.1), gcc 16.2.1, clang 23.1.7 and
tcc 0.9.28rc (2026-01-17).
gcc and clang used `-std=c11 -O0`. The three reference compilers used
`-w` to suppress warnings on the generated expressions and other inputs.
[Reproduce the measurements](CONTRIBUTING.md#compilation-benchmarks) or see
the [step 49 ranges and rebuilds](CONTRIBUTING.md#step-49-measurements).

The [step 50 rerun](CONTRIBUTING.md#step-50-measurements) on a shared
EPYC VM put kqcc ahead of tcc on the generated program and ahead of
gcc and clang on all five inputs. The machines and compiler versions
differ, so compare compilers within each run.

In [step 53](CONTRIBUTING.md#step-53-benchmarks) on the same VM, kqcc
beat tcc on Return 42 and the generated program. The closest loss was
stdio at 4.509 ms against 3.817 ms. The generated program changed
places with tcc between runs.

Use `tools/benchmark.py --extended` to measure startup, repeated system
headers, macro expansion and native multi-file builds separately.

## Roadmap

Steps 1–75 shipped in v0.1.0. [Step 76](#v020) starts the v0.2.0 roadmap.
See the [performance goals](TODO.md#open-performance-goals) and
[build results](CONTRIBUTING.md#git-redis-and-busybox).

- [x] **1. A running program.** `return 42` becomes a static ELF executable.
- [x] **2. Expressions and control flow.** Arithmetic, local variables, `if`,
      loops, function calls.
- [x] **3. Data.** Pointers, arrays, structs, strings, globals.
- [x] **4. Preprocessor.** `#include`, `#define` and the rest, up to a hello
      world through the system's `<stdio.h>`. This step introduced ELF objects
      and linking through gcc.
- [x] **5. The rest of C11.** The other integer types, unions, bitfields,
      floating point, `switch`, `goto`, variadic functions, function pointers,
      initialisers.
- [x] **6. Real programs.** Lua 5.4.8 and SQLite 3.50.4.
- [x] **7. Benchmarks** against `gcc -O0`, `clang -O0` and `tcc`.
- [x] **8. Built-in linker and parallel compilation.**
- [x] **9. Faster preprocessing.** Recognise header guards, store short
      tokens inline and pass expanded tokens directly to the parser.
- [x] **10. Performance observatory.** Measure compiler stages, memory and
      work done. Compare startup, header-heavy, macro-heavy and parallel builds.
- [x] **11. Release tuning and redundant work.** Compare release profiles and
      investigate parsing supported system declarations only once.
- [x] **12. KQ Atoms.** Evaluate compact tokens and interned identifiers for
      macro and symbol lookup. [Measurements](CONTRIBUTING.md#identifier-lookup).
- [x] **13. KQ Flow.** Stream tokens to the parser and expand macros on demand.
      [Measurements](CONTRIBUTING.md#streaming-preprocessing).
- [x] **14. KQ Header Tape.** Reuse scanned headers across translation units
      while evaluating directives in each file's own macro environment.
      [Measurements](CONTRIBUTING.md#shared-header-scanning).
- [x] **15. Faster lexical scanning.** Compare word-at-a-time and SIMD scanning
      with the baseline x86-64 implementation.
      [Measurements](CONTRIBUTING.md#lexical-scanning).
- [x] **16. Incremental compilation.** Reuse machine code for unchanged
      functions after validating their dependencies.
      [Measurements](CONTRIBUTING.md#incremental-compilation).

### Compilation speed and C compatibility

The speed goal is to beat `tcc` on median serial build time for at least
three of the five existing benchmarks. Use one process per source with
incremental caching off. Keep kqcc dependency-free and retain the built-in
linker.

- [x] **17. Fresh benchmarks and profiling.** Repeat the five benchmarks
      against gcc, clang and tcc after step 16. Update the published
      results and identify where kqcc spends the most time.
- [x] **18. Faster parsing.** Reduce the cost of parsing expressions,
      allocating memory and looking up types.
      [Measurements](CONTRIBUTING.md#faster-parsing).
- [x] **19. Incremental parsing.** Skip parsing unchanged functions when
      their dependencies can be validated. Check that incremental builds
      preserve diagnostics and match clean builds.
      [Measurements](CONTRIBUTING.md#incremental-parsing).
- [x] **20. Persistent header cache.** Reuse scanned system headers across
      invocations. Detect header changes and evaluate directives in each
      translation unit's macro environment.
      [Measurements](CONTRIBUTING.md#persistent-header-cache).
- [x] **21. Code generation fast paths.** Reduce the time it takes to
      emit machine code for common expressions.
      [Measurements](CONTRIBUTING.md#code-generation-fast-paths).
- [x] **22. C11 compatibility.** Address remaining language and ABI gaps.
      Test calls between kqcc and gcc in both directions.
- [x] **23. More real programs.** Try building and testing Git, Redis and
      BusyBox. [Results and remaining blockers](CONTRIBUTING.md#git-redis-and-busybox).

### Building Git and improving compilation speed

The first target is to compile all 406 C files for the unmodified Git
2.49.0 executable and link it with kqcc. Use the [step 23 build options
and smoke tests](CONTRIBUTING.md#git-redis-and-busybox) throughout.
Keep gcc as the reference and report any objects it still supplies.

- [x] **24. Large-file redirects.** Preserve the declared types of
      `readdir` and `getrlimit` with `_FILE_OFFSET_BITS=64`. Check the
      calls against glibc and retry the 15 rejected Git files.
- [x] **25. Trailing zero-length arrays.** Match gcc's size, alignment
      and member offsets for Linux's `struct sysinfo`. Build and test Git
      with its original header and zero gcc target objects.
- [x] **26. Static archives.** Read ordinary `.a` files in the built-in
      linker. Extract members on demand, honour command-line order and
      test repeated archives and malformed inputs.
- [x] **27. Link Git with kqcc.** Support the system zlib with `-lz`.
      Link Git's objects and archives with kqcc and compare repository
      operations with gcc, including packing and reading back objects.
- [x] **28. Refresh the speed measurements.** Repeat the [five serial
      benchmarks](#compilation-benchmarks) against gcc, clang and tcc.
      Profile the closest remaining loss and publish the
      [breakdown](CONTRIBUTING.md#step-28-profiles).
- [x] **29. Faster clean builds.** Reduce the largest measured cost from
      step 28. Compare all five medians before and after the change,
      verify the programs and report progress towards three wins over tcc.
      [Measurements](CONTRIBUTING.md#faster-clean-builds).

### More of BusyBox and Redis

Start from the [step 23 results](CONTRIBUTING.md#git-redis-and-busybox).
Rerun the affected build after each step. Record the first error per
rejected file and which objects the smoke tests exercise.

- [x] **30. BusyBox and glibc macros.** Resolve the conflicting
      `__attribute__` definitions without losing diagnostics for incompatible
      macros or silently discarding attributes that change layout.
      [Build results](CONTRIBUTING.md#git-redis-and-busybox).
- [x] **31. High-bit enumerators.** Match gcc's integer types and values
      for the flags in BusyBox and `<sys/epoll.h>`. Test promotions,
      comparisons and calls across object files.
      [Build results](CONTRIBUTING.md#git-redis-and-busybox).
- [x] **32. BusyBox applets.** Compile the implementations of `test` and
      `sort` with kqcc. Require those objects in the mixed build and
      compare exit status and output on successful and failing commands.
      [Build results](CONTRIBUTING.md#git-redis-and-busybox).
- [x] **33. Redis atomics.** Implement the integer atomic operations and
      memory orders used by `atomicvar.h`. Test with multiple threads
      and reject unsupported atomic types and operations.
      [Build results](CONTRIBUTING.md#git-redis-and-busybox).
- [x] **34. Extended precision.** Support x86-64 `long double` arithmetic,
      conversions and the System V ABI. Check fixed and variadic calls
      with gcc in both directions and retry the files blocked by `util.h`.
      [Build results](CONTRIBUTING.md#git-redis-and-busybox).
- [x] **35. Linux interfaces for Redis.** Handle `__builtin_clzl` in
      `dict.c` and the statement expression in `CPU_SET`. Verify the
      packed layout of `struct epoll_event` against gcc and test event
      delivery through `epoll_wait`.
      [Build results](CONTRIBUTING.md#git-redis-and-busybox).
- [x] **36. Redis server tests.** Require kqcc to compile the server,
      dictionary and event loop. Compare commands and database reloads
      with the gcc build over a private Unix socket. Report any remaining
      gcc objects and why they are needed.
      [Build results](CONTRIBUTING.md#git-redis-and-busybox).

### Compiling all of Redis and BusyBox

Keep the [step 36 sources, build options and tests](CONTRIBUTING.md#git-redis-and-busybox).
Use unmodified sources and keep every currently enabled applet. BusyBox
uses `defconfig` with signed `char` and `tc` disabled because the installed
Linux headers lack the CBQ definitions needed by both compilers.

| Target | Step 36 | Step 49 | C files still built by gcc |
|---|---:|---:|---:|
| Redis 7.2.7 `redis-server` | 92/93 | 93/93 | 0 |
| BusyBox 1.37.0 `busybox` | 468/571 | 571/571 | 0 |

These counts cover target C files. Track Redis's bundled libraries
separately. Host tools and assembly stay outside the counts. The system
linker can still be used while bringing up each target.

After each step, rerun [the affected build](tools/large_programs.py).
Record newly compiled files, the first error in each remaining file and
which new objects the tests exercise. Require the new objects on subsequent
runs. A file can expose another error once its first one is fixed.

- [x] **37. All 93 Redis server files.** Support the 64-byte alignment of
      `threads_pending` in `networking.c`. Compare size, alignment, array
      stride and the address of `io_threads_pending` with gcc. Require all
      93 objects from kqcc. Run the six upstream tests, socket commands
      and all four database reloads. Exercise threaded I/O with multiple
      clients.
- [x] **38. BusyBox array alignment.** Evaluate `sizeof` and `__alignof__`
      in alignment attributes, including on arrays whose initialisers
      determine their length. Match declarations such as `MAC_BCAST_ADDR`
      in `udhcp` to their definitions. Check addresses across object files.
- [x] **39. Packed and aligned fields.** Handle attributes on individual
      members and the other aligned objects in BusyBox. Compare offsets,
      sizes and unaligned reads and writes with gcc. Test `unzip` on
      valid and truncated archives.
- [x] **40. BusyBox macros.** Handle omitted variadic arguments in
      `find`'s `ACTS` macro and the system header conflicts over
      `KERNEL_VERSION` and `GRND_NONBLOCK`. Compare expansions with gcc
      and retain diagnostics for conflicting user macros.
- [x] **41. GNU expressions.** Support the local declarations, assignments
      and `if` statements in `get_unaligned_be32` and `xvfork`. Add
      `typeof` and the omitted middle operand in `a ?: b`. Test side
      effects and check that `a` runs once.
- [x] **42. Byte swaps and system headers.** Support the 16-, 32- and
      64-bit byte swaps and resolve remaining incomplete Linux types
      and missing declarations such as `prioritynames`. Compare
      `dd conv=swab` and checksums on binary input with gcc.
- [x] **43. Function-lifetime stack allocation.** Implement `alloca` for
      `shell/math.c` and the other callers. Check that allocations survive
      block exits alongside variable-length arrays and that calls stay
      aligned. Compare `ash` arithmetic and error handling with gcc.
- [x] **44. Remaining BusyBox C extensions.** Cover wide character
      constants, flexible member initialisers, function pointer conversions
      and returning a void expression. Reduce any newly exposed failures
      to tests and check each fix against gcc.
- [x] **45. All 571 BusyBox files.** Require every target C object from
      kqcc and verify that the final link keeps them. Compare the applet
      list and run the existing tests plus shell pipelines, file searches,
      archive round trips and failure cases. Check exit status, stdout,
      stderr and resulting files.

### Building and linking without gcc target objects

- [x] **46. Redis's bundled libraries.** Record the C inputs for hiredis,
      Lua, hdr_histogram and fpconv used by `redis-server`. Rebuild their
      archives with kqcc and require every C member from kqcc. Add Lua
      scripts to the socket tests and repeat the database reloads.
- [x] **47. Link Redis with kqcc.** Replay the server link with the
      built-in linker, including the bundled archives and required system
      libraries. Run the Redis tests with the resulting executable.
- [x] **48. Link BusyBox with kqcc.** Resolve dependencies across archive
      groups in the upstream link order and support the required system
      libraries. Repeat the applet and file comparisons. For both targets,
      run the final link with an empty `PATH` as for Git.
- [x] **49. Clean and incremental builds.** Measure clean builds, unchanged
      rebuilds and rebuilds after editing one source or a shared header
      for Git, Redis and BusyBox. Compare results with clean builds, report
      time and peak memory, and refresh the [five serial benchmarks](#compilation-benchmarks).

### Faster clean and incremental builds

Beat tcc on at least three of the [five serial benchmarks](#compilation-benchmarks)
with caching off. Keep the wins on Return 42 and the 3,000-function input
and stay ahead of `gcc -O0` and `clang -O0` on all five inputs.
Start with stdio. At step 49 it took 1.412 ms against tcc's 0.923 ms.
Closing that 0.489 ms gap takes more than the entire scan time measured
in [step 29](CONTRIBUTING.md#faster-clean-builds).

For Git, Redis and BusyBox, aim to cut median time by at least 25% on
unchanged rebuilds and 20% after editing one source, compared with a
clean build of the same inputs on each project. After a shared-header
edit, take at most 5% longer than a clean build. In
[step 49](CONTRIBUTING.md#step-49-measurements), a header edit changed
406 of 406 Git objects but only 4 of 137 Redis objects.

Keep one process per source, the built-in linker and no dependencies.
Check every incremental object against a clean build byte for byte.
Preserve warnings, errors and source locations.

- [x] **50. Repeatable measurements.** Rerun the five serial benchmarks.
      Extend [rebuilds.py](tools/rebuilds.py) to time clean builds, cache
      population, unchanged builds and both edits without `--stats`.
      Restore the original warm cache before each edit. Use one warm-up
      and eight timed rounds, rotate the order and publish medians and
      ranges. Collect peak memory, cache sizes and reuse counts separately.
      [Measurements](CONTRIBUTING.md#step-50-measurements).
- [x] **51. Account for the stdio gap.** Profile startup, header lookup
      and reads, scanning, directives, macro expansion, declaration
      handling and object writing. Check which costs also show up on
      Lua and SQLite. Rank them by time saved in trial builds.
      [Profiles and trials](CONTRIBUTING.md#step-51-profiles).
- [x] **52. Reduce header processing time.** Tackle the largest measured
      cost first. Test whether ordinary header lines can reach the parser
      with fewer copies or repeated checks. Compare preprocessed output,
      diagnostics and objects before and after each change.
      [Measurements](CONTRIBUTING.md#step-52-header-processing).
- [x] **53. Check progress against tcc.** Rerun all five inputs after
      each improvement. Profile the largest remaining cost and try a
      second independent change. Publish the win count, remaining gaps
      and any regressions. Use the same headers and flags throughout.
      [Measurements](CONTRIBUTING.md#step-53-benchmarks).
- [x] **54. Find the cost of a cache hit.** Measure input validation,
      cache reads and writes, preprocessing, parsing and object emission
      on the three large projects. Explain where time goes even when
      most functions are reused. Break down misses by reason.
      [Cache profiles](CONTRIBUTING.md#step-54-cache-profiles).
- [x] **55. Validate whole-file reuse.** Record the compiler version
      and build identity, effective options, source and header contents
      and include resolutions for each object. Check reuse decisions
      against clean builds before enabling them. Test same-size edits
      with unchanged timestamps, new headers earlier in the search path,
      changed macros and time-dependent builtins.
      [Validation results](CONTRIBUTING.md#step-55-whole-file-validation).
- [x] **56. Skip unchanged files.** Restore the complete object when
      all inputs match. Replay diagnostics exactly or recompile. Fall
      back to the existing compiler on a miss or damaged entry. Test
      missing output files, interrupted writes and concurrent workers.
      Measure unchanged and one-source rebuilds on all three projects.
      [Results](CONTRIBUTING.md#step-56-object-restoration).
- [x] **57. Reduce the cost of header edits.** For files that miss the
      whole-object cache, use the step 54 profile to cut repeated work.
      Compare files recompiled with objects that actually changed.
      Test edits to macros, record layouts and inline functions. Report
      the cost of checking and replacing entries when almost all change.
      [Results](CONTRIBUTING.md#step-57-header-edits).
- [x] **58. Verify both speed goals.** Repeat step 50 twice on the same
      machine. Count a tcc win only if kqcc has a lower median in both
      runs. Report each rebuild target separately, including cache
      population time, disk use and peak memory. Run `cargo test`, the
      five program checks and the Git, Redis and BusyBox comparisons.
      Publish the results and list any missed targets.
      [Results](CONTRIBUTING.md#step-58-speed-goals).

### Tracking and reusing work across edits

Use the step 58 results as the baseline. After each step, repeat the
Git, Redis and BusyBox edits. Compare objects byte for byte with clean
builds and check diagnostics and source locations. Report wall time,
peak memory and cache size, including the cost on a clean build.

- [x] **59. KQ Ripple.** Trace changes in macros, declarations and record
      layouts to the functions that depend on them. Add an opt-in report
      that distinguishes bodies parsed again, machine code regenerated
      and objects whose bytes changed. Check the report against the
      [source and header edits](tools/rebuilds.py), including the Redis
      macro change. Measure the overhead with tracing on and off.
      [Results](CONTRIBUTING.md#step-59-kq-ripple).
- [x] **60. KQ Capsule.** Extend the [function cache](src/codegen/cache.rs)
      to store each function's dependencies with its machine code and
      relocations. Use Ripple to identify candidates after a whole-file
      cache miss. Validate the body and dependencies, then bind references
      to the current symbols. Recompile if any check fails. Test an
      unrelated declaration inserted before a function, a changed field
      offset and a changed calling convention.
      [Results](CONTRIBUTING.md#step-60-kq-capsule).
- [x] **61. KQ Replay.** Start with a header whose tokens are already on
      [KQ Header Tape](src/preprocess/tape.rs). Record the effects of
      preprocessing and parsing it, including macro changes and declarations.
      Replay them only when the header, include resolutions and relevant
      compiler state still match. Otherwise process the header normally.
      Test different macro definitions, include order, shadowed names
      and warnings. Compare the time saved with the cost of validation.
      [Results](CONTRIBUTING.md#step-61-kq-replay).

### Faster incremental compilation

- [x] **62. Establish reproducible baselines.** Repeat the
      [step 50 protocol](CONTRIBUTING.md#step-50-measurements) twice
      on the same machine. Run the five serial benchmarks and the Git,
      Redis and BusyBox rebuilds separately to limit interference.
      Record the commit, toolchains, CPU, commands, medians and ranges.
      Collect peak memory, cache size and reuse counts in separate
      profiling runs. Compare with [step 58](CONTRIBUTING.md#step-58-speed-goals).
      [Results](CONTRIBUTING.md#step-62-reproducible-baselines).
- [x] **63. Reduce cache size.** Measure how much space duplicate header
      contents take in whole-object records. Share identical contents
      while preserving exact input checks. Test missing and damaged
      entries and compare disk use, population time and rebuild time.
      [Results](CONTRIBUTING.md#step-63-shared-header-contents).
- [x] **64. Extend KQ Capsule.** Handle multiple independent declaration
      changes before a function. Rebind references to current symbols
      and fall back to parsing when a dependency cannot be validated.
      Test insertions, removals, shadowing and changes to record layouts.
      [Results](CONTRIBUTING.md#step-64-multiple-declaration-edits).
- [x] **65. Extend KQ Replay.** Support guarded and nested headers.
      Check include resolution, macro state and scope before replay.
      Compare warnings and source locations with normal processing
      across different include orders and worker counts.
      [Results](CONTRIBUTING.md#step-65-guarded-and-nested-headers).
- [x] **66. Skip unnecessary parsing after header edits.** Use
      [KQ Ripple](CONTRIBUTING.md#step-59-kq-ripple) to identify
      functions reparsed after shared-header edits. Reduce that work
      and measure the cost of checking dependencies on each project.
      [Results](CONTRIBUTING.md#step-66-parsing-after-header-edits).
- [x] **67. Verify incremental performance.** Repeat the step 62 rebuilds.
      On each project, aim for at least 25% less time unchanged and 20%
      less after a single-source edit. Keep a shared-header rebuild
      within 5% of clean build time. Report each target in both runs
      and compare object bytes and diagnostics with clean builds.
      [Results](CONTRIBUTING.md#step-67-incremental-verification).

### Competing with tcc

- [x] **68. Reduce startup and filesystem overhead.** Profile Return 42
      and stdio with caching off. Measure the effect of changes to
      startup, file access and output replacement. Preserve input
      protection and existing outputs on failed writes.
      [Results](CONTRIBUTING.md#step-68-startup-and-output-replacement).
- [x] **69. Speed up system headers.** Use the
      [stdio profiler](tools/profile_stdio.py) to locate repeated work
      in header lookup, scanning, macro expansion and declaration
      filtering. Check the effect on stdio, Lua and SQLite.
      [Results](CONTRIBUTING.md#step-69-system-header-processing).
- [x] **70. Speed up parsing and machine-code generation.** Profile
      the generated 3,000-function program and real sources separately.
      Reduce the largest measured costs and check generated programs
      against gcc, including mixed-object calling conventions.
      [Results](CONTRIBUTING.md#step-70-integer-expressions).
- [x] **71. Repeat the five serial benchmarks.** Use one process per
      source with caching off. Count a win only when kqcc beats tcc
      in both runs. Aim for three wins including Return 42 and the
      generated program, and stay ahead of gcc and clang at `-O0`
      on all five inputs. Verify the programs and publish the results.
      [Results](CONTRIBUTING.md#step-71-serial-verification).

### First public release

- [x] **72. Improve GCC command-line and Makefile compatibility.**
      Try `CC=kqcc` with existing Makefiles. Prioritise options that
      block real builds, test their behaviour against gcc and document
      unsupported flags and any remaining build adjustments.
      [Results](CONTRIBUTING.md#step-72-makefile-compatibility).
- [x] **73. Improve diagnostics and compatibility coverage.** Test
      additional real-world C projects. Reduce failures to regression
      tests and check the messages and source locations for unsupported
      input. Update the compatibility notes with verified build results.
      [Results](CONTRIBUTING.md#step-73-compression-programs-and-diagnostics).
- [x] **74. Automate release builds.** Build downloadable x86-64 Linux
      binaries from a tagged revision. Package the licence and checksums,
      then test the packaged compiler on a clean system.
      [Results](CONTRIBUTING.md#step-74-tagged-release-builds).
- [x] **75. Publish v0.1.0.** Run the release checks, publish the
      binaries and document installation, supported C features, known
      limitations and measured performance, including any missed goals.
      [Results](CONTRIBUTING.md#step-75-release-verification).

### v0.2.0

Make everyday C builds faster and easier to debug. Track how much work
it takes to run `make CC=kqcc -j8` on upstream projects and publish the
flags and source changes each one still needs.

#### Faster incremental compilation

- [ ] **76. Establish v0.1.0 baselines.** Build the `v0.1.0` tag and repeat
      the [step 62 procedure](CONTRIBUTING.md#step-62-reproducible-baselines)
      twice on the same machine. Record the toolchains, commands, timing
      ranges, memory, cache sizes and reuse counts for later comparisons.
- [ ] **77. Profile incremental builds.** Separate cache validation,
      preprocessing and disk I/O costs for Git, Redis and BusyBox.
      Identify where shared-header edits cost more than clean builds.
- [ ] **78. Reduce redundant header reads.** Reuse file contents and
      lookup results where safe. Test edits, replaced files and changes
      in include search order against clean builds.
- [ ] **79. Extend KQ Replay.** Use the profiles to choose more complex
      headers to replay. Check macro state, include order, scope and
      diagnostics before enabling each case.
- [ ] **80. Extend KQ Capsule.** Reuse more function bodies across
      declaration changes. Reparse when a type, layout or symbol
      dependency cannot be validated.
- [ ] **81. Restore objects with `-MMD`.** Save enough information to
      regenerate Make dependencies on cache hits. Check header edits,
      missing dependency files and changes to output names and targets.
- [ ] **82. Manage cache size.** Report disk usage and reuse, add a
      configurable size limit and safely remove unused entries. Test
      cleanup with shared headers and concurrent builds.
- [ ] **83. Verify incremental performance.** Repeat the step 76 rebuilds
      twice. Compared with clean builds, aim to save at least 85% of
      elapsed time on unchanged builds and 80% after a single-source
      edit. Keep shared-header rebuilds within 5% of clean time. Compare
      object bytes, diagnostics and dependency files with clean builds.

#### Serial compilation speed

- [ ] **84. Profile startup and allocation.** Measure startup time,
      allocation counts and compiler binary size. Separate fixed costs
      from work that grows with the input.
- [ ] **85. Speed up system headers and macro expansion.** Measure
      improvements on the stdio, Lua and SQLite workloads. Check
      expanded tokens and source locations.
- [ ] **86. Reduce lexer and parser overhead.** Profile large translation
      units, including SQLite and the 3,000-function program. Check
      parsing time, peak memory and diagnostics.
- [ ] **87. Speed up machine-code emission.** Reduce the cost of common
      operations and verify generated programs and mixed gcc objects.
- [ ] **88. Reduce ELF and linker overhead.** Measure object writing
      and linking separately. Check relocations, archive resolution
      and dynamic imports.
- [ ] **89. Repeat the five serial benchmarks.** Use one process per
      source with caching off. Aim to beat tcc on Return 42, stdio and
      the generated program in both runs. Stay ahead of gcc and clang
      at `-O0` on all five inputs and verify every program.

#### Everyday development

- [ ] **90. Expand GCC command-line compatibility.** Prioritise options
      blocking upstream builds. Document and test their effects and
      reject unsupported combinations.
- [ ] **91. Add warnings and initial `-Wall` support.** Document the
      warnings enabled by the group. Test both valid and suspect code
      and check warning output on cache hits.
- [ ] **92. Improve diagnostics.** Add source ranges, optional colour
      and clearer explanations. Keep plain output usable in build logs.
- [ ] **93. Add basic DWARF line information with `-g`.** Verify source
      breakpoints and line stepping in GDB across multiple source files.
- [ ] **94. Improve C11 compatibility.** Enforce type qualifiers, starting
      with writes through `const`-qualified lvalues. Test accepted and
      rejected cases against gcc and clang.
- [ ] **95. Extend GNU C support.** Reduce real build failures to small
      test cases and implement the extensions that unblock those builds.
- [ ] **96. Test upstream Makefiles.** Try curl, nginx, Git, Redis,
      BusyBox and CPython. Record build and test results, required
      adjustments and remaining blockers for each project.

#### Reliability and release

- [ ] **97. Expand differential testing.** Compare 10,000 generated
      programs with gcc and clang. Record failing seeds and reduce
      discrepancies to regression tests.
- [ ] **98. Audit cache correctness and compiler stability.** Exercise
      invalidation, damaged caches, concurrent builds and malformed
      inputs in debug and release builds.
- [ ] **99. Review performance and regressions.** Repeat the step 76
      comparisons, run the full suite and review changes since v0.1.0.
      Publish results for every [performance goal](TODO.md#open-performance-goals).
- [ ] **100. Publish v0.2.0.** Update the documentation and changelog,
      automate publication of the tagged binary and checksum, and test
      installation from the public download on clean systems.

### Not planned

- Optimising the generated program. kqcc competes with `gcc -O0` on how
  long compiling takes.
- Other operating systems or processors.
- C++.

## Contributing

Bug reports and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md)
for how to build, test and submit a change, and [SECURITY.md](SECURITY.md) for
reporting a vulnerability.

## License

[MIT](LICENSE)
