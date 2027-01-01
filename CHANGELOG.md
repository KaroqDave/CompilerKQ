# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.2.0 - 2027-01-01

### Added

- Add `tools/cached_edits.py`, which compares
  [incremental builds](HISTORY.md#step-98-cache-and-stability-audit) with
  clean ones after random edits, with damaged caches and in parallel.

- Support the `__atomic` and `__sync` builtins on objects of 1 to 8
  bytes, `_Atomic` and `<stdatomic.h>`.

- Support `__thread`, `_Thread_local` and `<threads.h>`, also in the
  built-in linker. kqcc no longer defines `__STDC_NO_THREADS__`.

- Support computed goto, case ranges and designated array ranges.

- Support `L`, `u` and `U` strings and constants, multi-character
  constants and `\e`.

- Support common [GNU C builtins](HISTORY.md#step-95-gnu-c-support) for
  bit counting, overflow checks, branch hints, type selection and
  unreachable code.

- Support `__auto_type`, statement expressions with any scalar or void
  result, and enums used before their definition.

- Support `#pragma pack(1)` with `push` and `pop`, and alignments of up
  to 4096 bytes for static objects.

- Accept more attributes that are only hints, with or without system
  headers, and `asm("pause")`. `__attribute__` is now a predefined
  macro.

- A source can now redefine predefined macros as well, with a warning.

- Report `__int128` and `__uint128_t` as unsupported by name.

- Mark the [whole offending
  token](HISTORY.md#step-92-clearer-diagnostics) in errors, and the
  whole expression of a failed conversion along with both types. Add
  notes for earlier declarations, open brackets, missing semicolons and
  macro definitions.

- Suggest the likely name for misspelt variables, functions, types,
  members and keywords, and the header for common library names.

- Add `-fdiagnostics-color=auto|always|never`. By default, output stays
  plain when it does not go to a terminal, or when `NO_COLOR` is set.

- Add [warnings](HISTORY.md#step-91-warnings) with gcc's names: `-Wall`,
  `-Wextra`, `-W<name>`, `-Wno-<name>`, `-Werror`, `-Werror=<name>` and
  `-w`. They cover unused names and values, missing returns, suspicious
  operators and assignments in conditions, ambiguous `else`, empty
  bodies, `char` subscripts and the arguments of `printf` and `scanf`.
  Cached builds repeat them.

- Accept conversions between pointers that differ only in the signedness
  of their target, such as `int *` and `unsigned *`. `-Wall` or
  `-Wpointer-sign` reports them.

- With `-Werror`, a redefined predefined or command-line macro is an
  error.

- Enforce [type qualifiers](HISTORY.md#step-94-type-qualifiers). Writing
  to a const object, or assigning a record with a const member, is now
  an error. Redeclarations, `_Generic` and conditional expressions take
  const, volatile and restrict into account, and restrict requires a
  pointer to an object type.

- Add `tools/qualifiers.py`, which compares how kqcc, gcc and clang
  treat generated uses of qualifiers.

- Add `-g` (also `-g1` to `-g3`, `-ggdb` and `-gdwarf-5`), which writes
  [DWARF 5 line information](HISTORY.md#step-93-line-information-with--g).
  Breakpoints, stepping and backtraces work in gdb. Types and variables
  are not described yet.

- The built-in linker keeps the debugging information of its inputs,
  including objects from gcc, and then adds section headers and a symbol
  table to the executable. `strip` removes the debugging information
  again. Compressed debug sections are dropped with a warning.

- Accept [common gcc options](HISTORY.md#step-90-gcc-command-lines):
  `-O1` to `-O3`, `-Os`, `-Og`, `-pipe`, `-w`, gcc's warning names,
  `-x c`, `-` for standard input, `@file`, and the `-print-*` and `-dump*`
  queries. Options that need different code, such as `-fPIC`, `-shared`,
  `-static` and `-mno-red-zone`, are errors.

- Add the language modes `c99`, `c17`, `gnu99`, `gnu11` and `gnu17`. The
  default stays `c11`.

- Add `-include`, `-isystem`, `-iquote`, `-idirafter`, `-nostdinc`,
  `-M`, `-MM` and `-MD`.

- Add `-l` and `-L` for any library, `-r`, `-rdynamic`, and common `-Wl`
  options such as `-rpath`, `--as-needed`, `--whole-archive` and `-Map`.

- Fix programs that define a function their libraries also use, such as
  `malloc`. The libraries now call the program's version.

- A source can now redefine a macro from `-D`. kqcc prints a warning
  instead of an error, and nothing if a system header does it.

- `-l` is now ignored with `-c` and `-E`, as in gcc.

- Report cache size and reuse with `--cache-report`, remove unused
  entries with `--cache-clean` and keep a directory below a
  [size limit](HISTORY.md#step-82-cache-size) with `--cache-limit`.

- Report cache reads, checksums, header lookups and header reads
  separately in `--stats` for whole-object validation. The
  [incremental profiles](HISTORY.md#step-77-incremental-profiles) show
  where shared-header edits cost more than clean builds.

- Record [v0.1.0 performance baselines](HISTORY.md#step-76-release-baselines)
  from two runs of the five serial builds and the Git, Redis and BusyBox
  rebuilds, including memory, cache sizes and function reuse.

### Changed

- Compile [9–22% faster](HISTORY.md#step-89-serial-benchmarks) than
  v0.1.0 on the five benchmark inputs. kqcc beats gcc and clang at `-O0`
  on all of them and tcc on two, or three in one of two runs.

- Rebuild Git, Redis and BusyBox in
  [84–88% less time](HISTORY.md#step-99-performance-review) than a clean
  build when nothing changed, up from 69–72%.

- Compare [10,000 random programs](HISTORY.md#step-97-10000-random-programs)
  with gcc and clang. All of them agree.

- Build Git, nginx, curl, BusyBox, Redis and CPython with their
  [own makefiles](HISTORY.md#step-96-upstream-makefiles) and no source
  changes. Git's complete test suite passes.

- Keep the tokens of a macro call together in `-E` output.

- Ask the kernel for huge pages for large blocks of memory. SQLite
  compiles 9% faster and a generated file of 3,000 functions 5% faster,
  with 6 to 11 MB more peak memory.

- Write section headers in linked executables, so that `strip`, `objdump`
  and similar tools accept them.

- Leave `static inline` functions that nothing uses out of objects, as gcc
  does. Headers often define some that call functions which the program
  does not link.

- Start faster and link small programs in about half the time. Release
  binaries are static, and kqcc reads only the symbol tables of system
  libraries. Project builds take [5–10% less time](HISTORY.md#step-84-startup-and-allocation)
  with a new allocator.

- Restore unchanged objects with `-MMD` and write the
  [dependency file](HISTORY.md#step-81-restored-dependency-files) from
  the cache record. These builds used to compile again every time.

- Reuse function bodies after more [declaration changes](HISTORY.md#step-80-declaration-dependencies)
  in `--incremental` builds. A new field, enumerator, prototype or
  parameter type affects only the functions that depend on it.

- Extend [KQ Replay](HISTORY.md#step-79-kq-replay) to function-like
  macros, conditionals, `#undef`, `#pragma once`, declarations and headers
  of any size, including the macros in system headers. Compiling Git and
  BusyBox in one invocation takes 8% and 14% less time.

- Check unchanged headers by their metadata instead of rereading them,
  and record each include search once. Unchanged Git, Redis and BusyBox
  builds now take [85–89% less time](HISTORY.md#step-78-header-reads)
  than clean builds. kqcc compares contents when metadata is not reliable.

- Remove the persistent system header cache and the stored header copies.
  Both cost more time than they saved. Cache directories shrink by
  25–52% on those projects.

- Copy records of up to 64 bytes with plain moves instead of `rep movsb`.
  This covers assignment, arguments, results, `va_arg` and `va_copy`.
  Programs that pass small records by value run faster.

### Fixed

Found in a review before the release. Each has a regression test.

- **Preprocessor:** support `#pragma push_macro` and `pop_macro`, which
  were ignored. `#pragma weak` and `redefine_extname` are errors now
  instead of giving symbols the wrong binding or name.

- A backslash continues a line even if blanks follow it, as in gcc.
  Before, the next line of a `//` comment was compiled.

- `#include_next` works for names with a folder, such as
  `<sys/types.h>`, and for directories given twice.

- `#ifdef __has_include` is true, and macros in `#if` can expand to
  `defined` or `__has_include`.

- In the gnu modes, `, ##__VA_ARGS__` drops the comma when a macro's only
  argument is missing.

- `-E` keeps pragmas in its output.

- **Constants:** compare constant addresses as unsigned, fold left shifts
  of negative values, and accept infinities and NaN in initialisers, such
  as `static double x = INFINITY;`.

- `__builtin_types_compatible_p` tells distinct enums apart.

- Accept `_Static_assert` and barriers in statement expressions and
  `__extension__` before anonymous members.

- Computed gotos no longer use up the nesting limit of a file, and have
  line information with `-g`.

- **Linker:** reject static `ifunc` functions of gcc objects. Calls
  reached the function that picks the implementation.

- Export program symbols to all shared libraries that use them: those
  without exports of their own and those that only other libraries load.
  kqcc looks for the latter in the directories of `-rpath-link`, `-rpath`
  and `LD_LIBRARY_PATH` and warns if it cannot find one.

- Keep a library after `--as-needed` if another library needs it, and
  search `--start-group` archives for what the group's last library needs.

- Keep alignments above 64 bytes of objects imported from libraries, and
  import functions with protected visibility.

- Write an index of the unwinding tables of gcc objects, so that
  `pthread_exit`, cancellation and `backtrace` pass through them.

- Report a damaged object size in a shared library instead of running out
  of memory.

- **Warnings:** check the formats of `warn`, `err`, `syslog` and similar
  functions only if a system header declares them, and accept `%b`.

- `-Wreturn-type` respects case ranges and `noreturn` function pointers.
  `-Wunused-value` accepts statements such as `debug && (flags |= 4);`.

- Keep `unused`, `noreturn` and `format` attributes in macro arguments.

- Report 20,000 warnings in about 0.05 seconds instead of 2.

- **Output and caches:** write through symbolic links as gcc does.
  `-o /dev/stdout` could replace the link itself. Refuse to overwrite a
  shared library that is being linked.

- A build no longer fails when another build or a cleanup removes a cache
  entry at the same moment. `--cache-limit` counts every reuse of an
  entry as a use.

## 0.1.0 - 2026-12-29

### Changed

- Publish [kqcc v0.1.0](https://github.com/KaroqDave/CompilerKQ/releases/tag/v0.1.0)
  for x86-64 Linux. See the [installation instructions](https://github.com/KaroqDave/CompilerKQ/blob/v0.1.0/README.md#install-v010),
  [known limitations](README.md#known-limitations) and
  [verification results](HISTORY.md#step-75-release-verification).

- Automate [tagged release packaging](HISTORY.md#step-74-tagged-release-builds)
  and run the extracted compiler on Debian 12 and 13.

- Add [zlib and bzip2 checks](HISTORY.md#step-73-compression-programs-and-diagnostics)
  and source-located suggestions for missing POSIX declarations.

- Support [GNU Make dependency files](HISTORY.md#step-72-makefile-compatibility)
  with `-MMD`, `-MF`, `-MP`, `-MT` and `-MQ`. Accept `-O0`, `-std=c11`,
  `-pthread` and `-ldl` for compatible builds.

- Publish [two serial runs](HISTORY.md#step-71-serial-verification).
  kqcc beat gcc and clang at `-O0` on all five workloads twice and
  beat tcc twice on Return 42.

- Shorten [integer expression parsing and emission](HISTORY.md#step-70-integer-expressions)
  for ordinary locals, constants and binary operations.

- Reuse [system header searches and scanning work](HISTORY.md#step-69-system-header-processing)
  while retaining include order, source positions and macro expansion.

- Reduce [single-input startup and file operations](HISTORY.md#step-68-startup-and-output-replacement).
  Track opened input identities and atomically replace outputs using
  unnamed temporary files where available.

- Check diagnostics on every measured rebuild. Record [two isolated
  runs](HISTORY.md#step-67-incremental-verification) with object
  equality on all projects and outstanding header costs on Git and BusyBox.

- Restore [literal bytes](HISTORY.md#step-66-parsing-after-header-edits)
  with cached functions. Avoid reparsing subsequent bodies after line
  number changes that leave the literal data unchanged.

- Replay [guarded headers](HISTORY.md#step-65-guarded-and-nested-headers)
  and guard setup before nested includes. Resolve each child with the
  current translation unit's macros and search path.

- Extend [KQ Capsule](HISTORY.md#step-64-multiple-declaration-edits)
  to multiple independent insertions, removals and replacements of
  simple declarations. Recheck all referenced names before skipping a body.

- Share [large header contents](HISTORY.md#step-63-shared-header-contents)
  across object records. Check the original bytes and rebuild on
  missing, damaged or replaced cache files.

- Publish [two baseline runs](HISTORY.md#step-62-reproducible-baselines)
  for clean builds and incremental edits. Run each workload separately
  and report timing ranges, peak memory, cache sizes and function reuse.

- Restore whole objects and their warnings with `--incremental` after
  checking compiler identity, command-line options, source bytes,
  include resolutions and header contents. Reuse header reads after
  a miss. See [incremental builds](README.md#incremental-builds).
- Report validation and cache write times, reuse counts and miss
  reasons with `--stats`. Use `--verify-objects` to recompile predicted
  hits and compare the results while keeping the function and header
  caches active.
- Rebind calls and references by name with [KQ Capsule](HISTORY.md#step-60-kq-capsule).
  Eligible bodies can skip parsing after one unrelated declaration insertion.
- Replay simple typedefs and numeric macros from small shared user
  headers during multi-file builds with [KQ Replay](HISTORY.md#step-61-kq-replay).
- Publish [two runs of the speed checks](HISTORY.md#step-58-speed-goals)
  and track [remaining targets](TODO.md#open-performance-goals).

- Skip copying ordinary comment-only lines during preprocessing.
  Remove the temporary output directory without walking it after a
  successful rename. [Compare the five builds with tcc](HISTORY.md#step-53-benchmarks).

- Reuse header text on repeated includes within one translation unit.
  Skip macro table searches for identifiers whose initial and length
  rule out a match.

- Report directive handling separately in `--stats`. Add
  `tools/profile_stdio.py` to compare stdio builds, rank experimental
  compilers by time saved and profile the same stages on Lua and SQLite.

- Give each of the five build scenarios in `tools/large_programs.py --measure`
  one warm-up and eight timed runs. Rotate the order, restore the same warm
  cache before each rebuild and report medians and ranges. Collect peak
  memory, cache sizes and function reuse in a separate pass.

- Refresh the five serial compilation benchmarks. Add `--measure` to
  `tools/large_programs.py` to time clean and incremental builds of Git,
  Redis and BusyBox, report peak memory and compare every object with
  a clean build after source and shared header edits.

- Speed up clean builds by scanning identifiers faster, skipping empty
  lines in the preprocessor and passing ordinary system header tokens
  straight to the declaration filter.

- Refresh the five serial compilation benchmarks after linking Git with
  kqcc. Profile preprocessing on stdio, the closest loss to tcc.

- Speed up machine code generation for integer expressions, loads, stores
  and branches. Reuse space for pending jumps across functions.

- Reuse scanned system headers across builds with `--incremental`. Check
  header contents and evaluate directives with each source's macros.
  `--stats` reports persistent header hits and cache write time.

- Skip parsing unchanged function bodies with `--incremental` when their
  declarations and inputs match. `--stats` reports how many bodies were
  skipped. The cache now contains source text and expanded tokens.

- Speed up parsing by scanning parenthesised operands once, simplifying
  integer conversions, reusing declarator storage and indexing function
  signatures.

- Refresh the five serial compilation benchmarks after step 16 and
  report extended benchmark results and compiler profiles.

- Speed up lexical scanning with SSE2. The lexer and preprocessor share
  searches for line endings and block comment delimiters.

- Reuse scanned headers across C files in the same invocation, including
  parallel builds and `-E`. Each file keeps its own macros and include guards.
  `--stats` now reports header cache hits.

- Stream preprocessed tokens to the parser and expand macros on demand.
  This reduces peak memory on large inputs and lets an early C error
  surface before a later preprocessing error. Full builds can take longer.

- Speed up name lookup for typedefs and enumerators. Track disabled macros
  by definition ID during expansion and store up to three IDs inline.
- Use ThinLTO for release builds and reduce allocations when compiling
  programs that include system headers.

- Speed up compilation by skipping repeated reads of guarded headers,
  storing short token spellings inline and passing expanded tokens directly
  to the parser. The `-E` option still writes preprocessed C text.

### Fixed

- Avoid linking calls in disabled `if` and `?:` branches and after
  unconditional returns. Skip glibc's declaration of `alloca`, which
  needs compiler support.

- Match gcc 16's types and values for high-bit enum flags, including
  BusyBox's signed `1 << 31` and glibc's unsigned `EPOLLET`. Check shift
  counts without truncating them to the left operand's width.

- Accept BusyBox and glibc's empty `__attribute__` macros with different
  parameter names and predefine `__restrict` as `restrict`. Reject unsupported
  uses of layout attributes such as `packed` and `aligned`.

- Preserve the declared pointer types of glibc's `readdir` and `getrlimit`
  with `_FILE_OFFSET_BITS=64`. Calls and function pointers now reference
  the redirected ELF symbols.

- Translate C11 trigraphs before splicing lines and scanning comments.

- Recognise help and version flags only in option position.

- Report a command-line error for non-UTF-8 arguments instead of panicking.

- Decode escapes in `#line` filenames before expanding `__FILE__`.

- Discard storage and symbol references from unevaluated `sizeof` operands
  and `_Generic` controlling expressions.

- Match compatible array pointers in declarations, conversions and `_Generic`.

- Restore outer tags and enumerators after control statements.

- Protect included headers from output and incremental cache writes.

- Keep directives together across multiline block comments.

- Respect block scope and shadowing for external objects and functions.

- Align standalone arrays of 16 bytes or more for the x86-64 ABI.

- Keep aliases of imported library data at one address so glibc can
  initialise variables such as `environ`.
- Check input file identities once per build and preserve missing-source
  diagnostics during cache updates.
- Skip obsolete cache update payloads after replacing a snapshot.
- Reject a type name used as an expression when a typedef hides an outer
  variable with the same name.
- Preserve bit-field values through assignments, increments and comma
  expressions. Honour casts and field widths in arithmetic, `switch`,
  `sizeof` and `_Generic`.
- Use `unsigned int` for enums without negative values. Enumerator constants
  still have type `int`.
- Accept `(void *)0` as a null pointer constant for callbacks and conditional
  expressions. Fold comparisons with zero on either side.
- Resolve tentative globals to their final definitions, including references
  made before the initialiser.
- Emit a single external definition for shared inline functions and accept
  storage and function specifiers in any order.
- Skip unused directive text, preserve diagnostic text and give independent
  macro invocations separate expansion budgets.
- Reject unsupported layout pragmas including `pack`, `ms_struct` and
  `scalar_storage_order` in both `#pragma` and `_Pragma`.
- Refuse to overwrite the input source and preserve an existing executable
  if writing its replacement fails.
- Enforce the nesting limit across combinations of expression operators.
- Join backslash-continued lines before recognizing comments and literals.

### Added

- Trace candidate dependencies with [`--ripple`](README.md#tracing-an-edit).
  See which bodies were parsed, which functions needed new machine code
  and which outputs changed byte for byte.
- Compare cache behaviour and check reported object changes with
  `tools/large_programs.py --profile-cache` and `--profile-ripple`.

- Search static archives in groups and import resolver symbols with
  `-lresolv`. Link BusyBox using kqcc with an empty PATH.

- Link redis-server with kqcc using the upstream object and archive order,
  then test commands, scripting and persistence.

- Build all 44 C members of the four Redis dependency archives. Add
  `__builtin_clzll` and integer `__atomic_compare_exchange_n`.

- Require all 571 BusyBox C objects. Check archive contents, the applet
  list, shell pipelines, file searches and compressed tar round trips.

- Support wide character constants, static flexible member initializers,
  void expression returns, void pointer arithmetic and function pointer
  conversions through void pointers. Handle GNU variadic comma pasting.

- Allocate function-lifetime stack space with alloca, including during
  argument evaluation and inside blocks containing variable-length arrays.

- Implement 16-, 32- and 64-bit byte swaps and import Linux signed
  types, system prototypes without extern and initialized syslog tables.

- Support typeof, the GNU omitted conditional operand and integer statement
  expressions with local declarations, assignments and if statements.

- Allow omitted variadic macro arguments and let installed headers
  replace fallback definitions while diagnosing conflicting user macros.

- Support packed and aligned members and alignment on scalar and record
  objects. Compare BusyBox unzip on compressed and truncated input.

- Evaluate array alignment expressions and carry alignment from declarations
  to definitions, including arrays with inferred bounds.

- Support 64-byte aligned records in static storage and compile all
  93 Redis server sources. Test threaded reads and writes with 16 clients.

- Support automatic variable-length arrays, runtime strides and `sizeof`,
  including multidimensional array parameters. Accept UTF-8 in ordinary
  and `u8` strings and encode `\u` and `\U` escapes.

- Compile Redis's `server.o` with kqcc. Compare commands over a private
  Unix socket and load each build's database with both servers.

- Support packed records without bit-fields, `__builtin_clzl` and
  integer results in GNU statement expressions. Compile Redis's dictionary,
  event loop and CPU affinity code. Check event delivery with `epoll_wait`
  and compare Redis's dictionary test with gcc.

- Support x86-64 `long double` literals, arithmetic, conversions and
  fixed and variadic calls with gcc. Compile BusyBox's `od` applet and
  compare its extended-precision output with gcc.

- Support the five GNU integer atomic builtins used by Redis with relaxed
  and sequentially consistent ordering. The Redis build now requires
  `zmalloc.o` from kqcc and compares allocator statistics with gcc.

- Compile BusyBox's `test` and `sort` applets. Support array alignment
  attributes up to 16 bytes, the empty asm memory barrier and the
  statement expressions used by BusyBox's character predicates.

- Link the system zlib with `-lz`. kqcc now compiles and links Git 2.49.0.
  The [Git smoke tests](HISTORY.md#git-redis-and-busybox) compare
  packing and reading back objects with gcc.

- Link ordinary `.a` archives with the built-in linker. Extract members
  on demand in command-line order and search an archive again when it
  appears more than once.

- Support trailing zero-length array members, including the padding in
  Linux's `struct sysinfo`. kqcc now compiles all 406 C files for the
  unmodified Git 2.49.0 executable.

- Test Git, Redis and BusyBox against gcc with `tools/large_programs.py`.
  [Build results](HISTORY.md#git-redis-and-busybox) cover build
  flags, object counts and comparisons with gcc.
- Accept named variadic macros such as `#define F(args...) f(args)` and
  `register` at the start of a parameter declaration. Define `__linux`
  alongside `__linux__`.

- Pass and return fixed-size structs and unions by value, including mixed
  integer and floating-point records and variadic arguments. Read records
  with `va_arg` and call functions such as `div` and `ldiv` from `<stdlib.h>`.
- Accept `_Noreturn` on function declarations and definitions.

- Reuse machine code between builds with `--incremental <dir>`. For
  functions parsed again, kqcc checks the resolved tree and rebinds
  calls and addresses. `--stats` reports the number of functions reused.

- Report compilation times, work counters and memory use with `--stats`.
  Run `tools/benchmark.py --extended` to compare startup, header-heavy and
  macro-heavy inputs, and serial and parallel multi-file builds.

- Compile multiple C sources in parallel. Use `-j N` to limit the number
  of workers and `-c` to write a separate object for each source.
- Link C sources and x86-64 ELF objects directly in kqcc, including
  dynamic imports from glibc and the math library with `-lm`.

- Compare compilation times against `gcc -O0`, `clang -O0` and `tcc` with
  `tools/benchmark.py`. Check the resulting programs before reporting times.
- Build Lua 5.4.8 and SQLite 3.50.4 from unmodified release sources. Use
  `tools/real_programs.py` to compare bytecode and database files with gcc.
- Pass fixed-size integer and pointer records by value, including calls
  that split the argument list between registers and the stack. Records
  larger than 16 bytes can also contain floating-point fields.
- Support flexible array members, anonymous structs and unions, `__func__`
  and empty file-scope declarations.
- Import supported system records, enums, array and callback typedefs.
  Provide float and double limits for `<float.h>` and accept decimal overflow
  to infinity as used by glibc's `HUGE_VAL` and `HUGE_VALF`.

- Compile signed and unsigned integer types, `_Bool`, `float`, `double`,
  casts, `sizeof`, `_Alignof`, enums, typedefs, `_Generic` and `_Static_assert`.
- Use unions, bit-fields, compound literals, brace and designated initialisers.
- Use `switch`, `goto`, function pointers, `void` results and `static` storage.
- Define variadic functions with `<stdarg.h>`, pass floating arguments to
  the system C library and accept `main(int, char **)`.

- Preprocess includes, macros, conditionals and line directives. Use `-E`
  for expanded output, `-I` for include paths and `-D`/`-U` for macros.
- Compile calls through the system's `<stdio.h>`, including `puts` and
  `printf`, and resolve their libc imports with the built-in linker.
- Write relocatable x86-64 ELF objects with `-c` for use with `gcc -no-pie`.

- Object pointers, pointer arithmetic, fixed-size arrays and indexing.
- Structs with `.` and `->` member access, nested members and assignment.
- Signed `char`, character constants, escaped strings and char array initialisers.
- Global variables with zero, constant and address initialisers.
- Functions with integer or pointer parameters and results, calls with any
  number of arguments, recursion and prototypes.
- Local variables with initialisers, block scope and shadowing.
- The arithmetic, bitwise, shift, comparison and logical operators, `?:`, the
  comma operator, assignment and the compound assignments, `++` and `--`.
- `if`/`else`, `while`, `do`/`while`, `for`, `break` and `continue`.
- Errors for undeclared names, wrong argument counts, assignments to
  something that is not a variable, and for the parts of C that are not
  supported yet, named as such.
- A limit of 10,000 nesting levels, reported as an error when exceeded.
- Write self-contained programs directly as static x86-64 Linux executables,
  without an assembler or a linker.
- Reports errors as `file:line:col`, with the source line and a caret under
  the place the error was found.
- `-o <output>`, `--help` and `--version` options.
- Test suite that compares every test program against the one gcc builds from
  the same source.
