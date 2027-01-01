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

- **Types:** `_Bool`, signed and unsigned integers from `char` to `long long`,
  `float`, `double`, `long double`, `void`, enums, typedefs and 64-bit pointers. Plain `char`
  is signed; `short` is 16 bits, `int` 32, and `long` and `long long` 64.
  [Integer expressions](HISTORY.md#step-70-integer-expressions)
  have shorter parsing and emission paths for common `int` operations.
  The [serial comparison](HISTORY.md#step-71-serial-verification)
  covers these operations in a 3,000-function program.
  Enum objects use `unsigned int` or `unsigned long` for nonnegative ranges
  and `int` or `long` for ranges that include negative values. As in gcc 16,
  the constants have type `int` if all values fit. Otherwise they take the
  enum's type at the closing brace. kqcc rejects ranges and implicit
  increments that require integers wider than 64 bits. BusyBox's
  `1 << 31` evaluates to `-2147483648` and glibc's `EPOLLET` to `2147483648u`.
  Typedefs and enumerators share a
  [scoped name index](HISTORY.md#identifier-lookup) that restores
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
- **Lexical scanning** uses [SSE2](HISTORY.md#lexical-scanning) to
  check whether a file needs preprocessing and to find line endings and
  comment delimiters. It runs on baseline x86-64.
- **Parsing** distinguishes casts from grouped expressions in one pass,
  reuses storage for nested declarators and looks up function types by
  signature. [Parser measurements](HISTORY.md#faster-parsing) compare
  build times and allocation counts.
- **Code generation** handles integer literals directly in binary expressions
  and writes common instructions in a single buffer append.
  [Measurements](HISTORY.md#code-generation-fast-paths) compare emission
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
  searches](HISTORY.md#step-69-system-header-processing) and
  [reuses header text](HISTORY.md#step-52-header-processing)
  by resolved path. Each inclusion applies the current macros. A matching
  `#ifndef`, `#define` and `#endif` lets kqcc skip the header entirely
  while the guard macro remains defined. The
  [scanner](HISTORY.md#step-53-benchmarks) skips copying ordinary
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
  [Release tuning and header measurements](HISTORY.md#release-tuning)
  cover the cost of importing these declarations.
- **Real programs** tested against gcc include the Lua 5.4.8 interpreter and
  bytecode compiler and the SQLite 3.50.4 engine and shell.
  [Build and compare them locally](CONTRIBUTING.md#real-programs).
  The [compression checks](HISTORY.md#step-73-compression-programs-and-diagnostics)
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
  [Build results](HISTORY.md#git-redis-and-busybox).
- [Compilation benchmarks](#compilation-benchmarks) compare kqcc with
  gcc, clang and tcc on small files, generated C, Lua and SQLite.
  [Faster preprocessing](HISTORY.md#faster-clean-builds) cuts clean
  build times for stdio, Lua and SQLite.
- [Compilation statistics](HISTORY.md#profiling-kqcc) with `--stats`:
  stage timings, token and macro counts, allocations and peak resident memory.
  The [stdio profile](HISTORY.md#step-51-profiles) separates directive
  handling from header lookup, reads and macro expansion.
- **[v0.1.0](https://github.com/KaroqDave/CompilerKQ/releases/tag/v0.1.0)**
  includes the compiler, licence, sample, documentation and build information.
  The [packaging script](HISTORY.md#step-74-tagged-release-builds)
  tests the archive on Debian 12 and 13.
- **[Makefile support](HISTORY.md#step-72-makefile-compatibility)**
  for compiling single sources with `-MMD` and user-header dependencies.
  The Lua Makefile builds with adjusted compiler and linker flags.
- **Parallel compilation** of independent source files with a shared job
  limit. Each file has its own preprocessor, parser and code generator.
  A [single input](HISTORY.md#step-68-startup-and-output-replacement)
  can use the main thread when the stack limit permits it.
  [KQ Replay](HISTORY.md#step-79-kq-replay) applies the macros and
  declarations recorded from a shared header when the macros it tests
  match. It stops before a nested include, warning or macro expansion
  and processes the rest of the header normally.
- **Incremental compilation** with `--incremental <dir>`. Skip parsing
  unchanged function bodies when their dependencies match. Restore [string literals](HISTORY.md#step-66-parsing-after-header-edits)
  at their original offsets. For bodies parsed again, reuse machine
  code when the resolved trees match. `--stats` reports all three counts,
  time spent validating inputs and reasons for cache misses. The
  [incremental build guide](#incremental-builds) explains how to
  check reuse and compare the output with a clean build.
  [KQ Capsule](HISTORY.md#step-60-kq-capsule) can skip bodies
  across [multiple changes](HISTORY.md#step-64-multiple-declaration-edits)
  to declarations. It parses only the functions that
  [depend on them](HISTORY.md#step-80-declaration-dependencies).
  Add [`--ripple`](HISTORY.md#step-59-kq-ripple) to both builds
  to trace dependencies, see which functions needed parsing or new code
  and check whether each output changed.
  On a [whole-object hit](HISTORY.md#step-56-object-restoration),
  kqcc skips compilation, restores the object and replays its warnings.
  An unchanged header costs [one metadata check](HISTORY.md#step-78-header-reads).
  In [two v0.1.0 runs](HISTORY.md#step-76-release-baselines) on Git,
  Redis and BusyBox, object bytes and diagnostics matched clean builds
  for unchanged inputs, single-source edits and shared-header edits.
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
  --cache-limit <size>  remove the least recently used entries above a size
                 such as 500M or 2G
  --cache-report <dir>  show the size and use of a cache directory
  --cache-clean <dir>   remove entries that no current source can use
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
Preprocessing with `-E` bypasses the disk cache.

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
| Header cache | [`src/preprocess/tape.rs`](src/preprocess/tape.rs), [`replay.rs`](src/preprocess/tape/replay.rs) | Shares header tokens and eligible declarations between workers. |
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

The [v0.1.0 baselines](HISTORY.md#step-76-release-baselines)
cover two runs on a Ryzen 9 9950X3D under WSL2. kqcc beat gcc and
clang at `-O0` on all five serial inputs twice. It beat tcc only on
Return 42.

On Git, Redis and BusyBox, unchanged builds took 69–72% less time
than clean builds. Single-source edits saved 68–71%. Only Redis met
the [shared-header target](TODO.md#open-performance-goals) in both
runs. Git and BusyBox took 19–26% longer than a clean build after
a shared-header edit.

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

Steps 1–84 are done and v0.1.0 is released. [ROADMAP.md](ROADMAP.md) lists
the open steps for v0.2.0 and what is not planned. [HISTORY.md](HISTORY.md)
has the completed steps with their measurements.

## Contributing

Bug reports and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md)
for how to build, test and submit a change, and [SECURITY.md](SECURITY.md) for
reporting a vulnerability.

## License

[MIT](LICENSE)
