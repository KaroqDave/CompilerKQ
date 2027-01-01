# Contributing

Thanks for your interest in kqcc. This page covers how to build and test it,
and what a change needs before it can be merged.

## Setup

You need x86-64 Linux, glibc development headers and Rust 1.85 or newer.
The tests need zlib and glibc resolver development files and glibc 2.34 or newer for pthread
functions in libc. They use gcc as the reference
compiler, GNU `ar` to build static archives, GNU `timeout` to bound program
execution, and `sh` to simulate a failed write. With gdb installed, they
also set breakpoints and step through programs built with `-g`.

```sh
cargo build
cargo test
```

CI runs formatting and Clippy on stable Rust and the tests on both
stable and Rust 1.85. Run these checks before opening a pull request.

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

For changes to the benchmark or profiling tools, also run
`python3 tools/test_benchmark.py`. These tests check the measurements
and comparisons without requiring the upstream project trees.

## Rules for a change

**No dependencies.** kqcc uses the Rust standard library and nothing else.
Start-up time and build time are part of what the project is about, and a
compiler is small enough to own every line of. A pull request that adds a crate
will not be merged.

**Every feature comes with tests.** Add a program to `tests/run` for each new
thing kqcc accepts, and one to `tests/errors` for each new error it reports.

**Reject what is not supported.** Source that kqcc cannot compile correctly
must produce an error. Accepting it and generating wrong code is the worst
thing a compiler can do.

**Follow the roadmap.** The [roadmap](ROADMAP.md) lists the planned
steps. See [open performance goals](TODO.md#open-performance-goals)
for outstanding work. Discuss new roadmap proposals in an issue first.

## Adding a test

A test is one C file. No registration is needed; the harness in
[`tests/suite.rs`](tests/suite.rs) picks up every `.c` file in the two folders.

**A program that must work** goes in `tests/run`. It is compiled with kqcc and
with `gcc -O0 -trigraphs`, both executables are run, and their exit status and standard
output must match. The program therefore needs defined behaviour: if gcc is
free to do something else, the test proves nothing.
For a program that needs a system library, put `// link: -lz` or
`// link: -lm` on the first line. Both compilers receive the flags.

```c
// Exit codes keep only the low 8 bits: 300 becomes 44.
int main(void) { return 300; }
```

**A program that must be rejected** goes in `tests/errors`. Its first line
names text that kqcc's error output must contain. Include the line and column
so the position is tested too.

```c
// expect-error: 2:28: error: expected ';', found '}'
int main(void) { return 42 }
```

Keep each test to one behaviour and name the file after it. Multi-file
driver and linker checks belong in `tests/suite.rs`. The programs in
`tests/debug` are for the tests of `-g`, which depend on their line
numbers. The mixed-object tests link each combination with both kqcc and gcc.

**Warnings** have their own harness in [`tests/warnings.rs`](tests/warnings.rs).
A line of `tests/warnings/suspect.c` lists the warnings it deserves, and
`valid.c` must stay silent. gcc has to agree with both. When a warning is
in doubt, do not report it.

[`tests/diagnostics.rs`](tests/diagnostics.rs) checks the complete output of
an error: the marked range, notes, suggestions and colours.

### Testing incremental changes

Use the [traced edit](README.md#tracing-an-edit) for a quick check.
For driver tests in [`tests/suite.rs`](tests/suite.rs), create a private
directory with `incremental_dir` and keep the source path fixed between
builds. Check these paths separately.

1. Compile without `--incremental` for the expected bytes, exit status
   and diagnostics. Repeat that reference build for each edited input.
2. Populate an empty cache. Rebuild unchanged with `--stats` and check
   `objects restored`. Remove the output between builds to test that
   the cache can recreate it.
3. Add `--verify-objects` to exercise the function cache
   on a predicted hit. Check `whole-object mismatches` explicitly. The
   compiler uses the freshly generated result even on a mismatch.
4. Change one input at a time. Compare objects byte for byte and check
   warnings, errors and source locations against the clean reference.
   Keep the diagnostic text separate from stats and Ripple reports.

To test [KQ Replay](HISTORY.md#step-61-kq-replay), pass multiple sources to one
invocation with `-j1` for deterministic counts. Repeat with parallel
workers to check outputs and diagnostic order. Separate compiler
processes do not share the in-memory tape.

## Tools beyond the test suite

The scripts in [`tools`](tools) look for bugs the test suite cannot see.
They need Python 3 and a release build (`cargo build --release`), and are run
by hand; CI does not run them. Run them after changing the parser or the code
generator.

| Script | What it checks | Also needs |
|--------|----------------|------------|
| [`random_programs.py`](tools/random_programs.py) | Generates random C programs and compares what they do when built with kqcc and with gcc, or with clang as well. | gcc |
| [`check_alignment.py`](tools/check_alignment.py) | Steps through programs built by kqcc and checks that the stack is aligned whenever a function starts, as the ABI requires. Nothing else notices when it is not. | gdb |
| [`qualifiers.py`](tools/qualifiers.py) | Generates small files that write through, redeclare, select and convert qualified types. kqcc must accept or reject each one like gcc, unless clang disagrees. | gcc, optionally clang |
| [`malformed_inputs.py`](tools/malformed_inputs.py) | Mutates programs and generates random inputs. kqcc must either compile or report an error, never crash or hang. | |
| [`cached_edits.py`](tools/cached_edits.py) | Edits generated projects at random, damages their caches and runs builds in parallel. Incremental builds must give the same objects, messages and dependency files as clean ones. | |

```sh
tools/random_programs.py --count 2000
tools/random_programs.py --count 10000 -j16 --clang clang
tools/check_alignment.py tests/run/calls.c tests/run/stack_arguments.c
tools/qualifiers.py --count 5000
tools/malformed_inputs.py
tools/malformed_inputs.py --kqcc target/debug/kqcc
tools/cached_edits.py --count 100
```

Each exits with status 1 when it finds a problem and keeps the input that
showed it in `kqcc-failures/`. Once the bug is fixed, reduce that input to a
small program and add it to `tests/run` or `tests/errors`.

When adding syntax, teach `random_programs.py` to generate it and add its
tokens to the list in `malformed_inputs.py`.

`random_programs.py --emit 1 --functions 3000` prints one large program, which
is useful for timing the compiler.

### Real programs

[`tools/real_programs.py`](tools/real_programs.py) builds the Lua interpreter,
Lua bytecode compiler, SQLite engine and SQLite shell with both kqcc and
`gcc -std=c11 -O0`. kqcc compiles the Lua sources in one parallel invocation
and links its own objects with `-lm`. The reference build uses `gcc -no-pie`.
Use glibc 2.34 or newer for the dynamic loading and threading functions
in libc. The two interpreters
run the same script and read bytecode from both compilers. Both shells read
each other's databases after inserts, indexing and a rollback. The script
compares query results and runs `PRAGMA integrity_check`.

Use the unpacked [Lua 5.4.8 source](https://www.lua.org/ftp/lua-5.4.8.tar.gz)
and [SQLite 3.50.4 amalgamation](https://www.sqlite.org/2025/sqlite-amalgamation-3500400.zip).
Pass the directories containing `lua.c` and `sqlite3.c`, respectively.

```sh
cargo build --release
tools/real_programs.py lua-5.4.8/src sqlite-amalgamation-3500400
```

The script uses a temporary build directory and leaves the sources untouched.
Lua uses `LUA_USE_LINUX` and `LUA_COMPAT_5_3`. The SQLite engine uses its
defaults. The shell uses `-D_DEFAULT_SOURCE` for POSIX declarations and
`-DSQLITE_DISABLE_LFS` to keep the native 64-bit file offsets used in
the published benchmarks. The shell also passed the step 24 comparison
without `-DSQLITE_DISABLE_LFS`.

#### Git, Redis and BusyBox

[`large_programs.py`](tools/large_programs.py) builds all three projects
with gcc, rebuilds every target C object with kqcc and compares what the
programs do. Use freshly unpacked Git 2.49.0, Redis 7.2.7 and BusyBox
1.37.0. The upstream makefiles run in temporary copies.

```sh
cargo build --release
tools/large_programs.py -j16 git-2.49.0 redis-7.2.7 busybox-1.37.0
```

For incremental builds, add one of these options. Each applies the
[same edits](tools/rebuilds.py) and compares objects with clean builds.

| Option | Purpose |
|---|---|
| `--measure` | Time clean, unchanged and edited builds. |
| `--profile-cache` | Sum stage times and reuse counters and compare diagnostics. |
| `--profile-ripple` | Trace the edits with KQ Ripple. |

[HISTORY.md](HISTORY.md#git-redis-and-busybox) has the download links,
build options and results of each step.

### Compilation benchmarks

Install gcc, clang and tcc, then run the benchmark on an otherwise idle
machine. The default inputs are [return_42.c](tests/run/return_42.c),
[stdio.c](tests/run/stdio.c) and a single file generated by
`tools/random_programs.py --emit 1 --functions 3000`.

```sh
cargo build --release
tools/benchmark.py
```

For a quick check, use `--runs 1 --functions 10`. Pass either or both source
directories from [Real programs](#real-programs) to time full builds as well.
The [README results](README.md#earlier-serial-benchmarks) used this command
with the process pinned to logical CPU 4. Choose an available CPU on your
machine or leave out `taskset -c 4`.

```sh
taskset -c 4 tools/benchmark.py --runs 8 \
    --lua-src lua-5.4.8/src --sqlite-src sqlite-amalgamation-3500400
```

Each compiler builds the same files once to warm up, then five times by
default. The starting compiler rotates each round. The timer covers a
serial build from C sources to fresh object files, including process startup,
preprocessing and assembly where needed. Each source gets its own `-c`
invocation. Source generation, cleanup, linking and execution all happen
outside the timer. The tool reports the median and range in milliseconds.
The last column divides each median by kqcc's median for that input.

The script links the last round's objects with `gcc -no-pie` and compares
exit status and standard output against gcc before reporting times. For
Lua and SQLite it runs the same cross-build checks as `real_programs.py`
across all four compilers. For tcc objects it includes the runtime archive
reported by `tcc -print-search-dirs` when available and disables the unwind
table header to accommodate overlapping entries in some tcc builds.

Run `python3 tools/test_benchmark.py` to test the timing and output checks
with Python and gcc alone.

Add `--extended` to time a fresh process answering a version query, a
nine-file build sharing system headers and a file with 1,024 nested macro
calls. Startup includes printing the version to `/dev/null`; this is not a
cold filesystem cache test. For multi-file inputs with identical flags
(including Lua but not SQLite), compare the usual one-process-per-file
`kqcc` row with one `kqcc -c` invocation at `-j1` and `-j4`. Set `--jobs N`
to change the second limit. Leave multiple CPUs available for this comparison.
All object builds go through the same program checks.

```sh
tools/benchmark.py --extended --jobs 4 --runs 5
```

## Code style

- `cargo fmt` decides the formatting.
- Comment the *why*, not the *what*: a rule from the C standard, a requirement
  of the ABI or the kernel, a reason a simpler approach does not work. Leave
  out comments that restate the code.
- Error messages are for the person who wrote the C program. Say what was
  expected and what was found, and point at the exact place.
- Preprocessing tests can put supporting headers next to their C files.
  Compare against the installed headers, not copies of them.
- Parser code lives in `src/parser.rs` and `src/parser/`. The rules for
  object sizes, alignment and member lookup live in `src/types.rs`.
- Every instruction the code generator emits gets a named method on `Asm`.
  Changes to the calling convention need a mixed-object test in both
  directions: gcc calling kqcc and kqcc calling gcc.

## Commits and pull requests

Commit messages use [Conventional Commits](https://www.conventionalcommits.org/)
prefixes: `feat:`, `fix:`, `docs:`, `test:`, `perf:`, `chore:`. Keep each commit
to one change.

A pull request should say what it changes and why, and add a line to the
`Unreleased` section of [CHANGELOG.md](CHANGELOG.md) when users would notice
the change.

Commits and pull requests carry no AI attribution; see [AGENTS.md](AGENTS.md).

## Reporting a bug

Open an issue with the smallest C file that shows the problem, the command you
ran, and what happened. The most useful reports are:

- **Wrong code:** a program that behaves differently when built with kqcc and
  with gcc.
- **A crash:** kqcc should never panic, whatever it is given.
- **A bad error message:** one that is misleading or points at the wrong place.

For an incremental bug, include the initial inputs, the edit and the
commands in order. Say whether a clean build or `--verify-objects`
changes the result. Review reports for private paths and definitions
before sharing them. Keep cache files private.

For security issues, see [SECURITY.md](SECURITY.md).
