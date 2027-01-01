# History

Completed roadmap steps, then the measurements and test results recorded
for them. This file is for reference: search for the step or heading you
need. [ROADMAP.md](ROADMAP.md) lists the open steps and
[CONTRIBUTING.md](CONTRIBUTING.md) explains how to build, test and measure.

## Completed steps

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
      macro and symbol lookup. [Measurements](#identifier-lookup).
- [x] **13. KQ Flow.** Stream tokens to the parser and expand macros on demand.
      [Measurements](#streaming-preprocessing).
- [x] **14. KQ Header Tape.** Reuse scanned headers across translation units
      while evaluating directives in each file's own macro environment.
      [Measurements](#shared-header-scanning).
- [x] **15. Faster lexical scanning.** Compare word-at-a-time and SIMD scanning
      with the baseline x86-64 implementation.
      [Measurements](#lexical-scanning).
- [x] **16. Incremental compilation.** Reuse machine code for unchanged
      functions after validating their dependencies.
      [Measurements](#incremental-compilation).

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
      [Measurements](#faster-parsing).
- [x] **19. Incremental parsing.** Skip parsing unchanged functions when
      their dependencies can be validated. Check that incremental builds
      preserve diagnostics and match clean builds.
      [Measurements](#incremental-parsing).
- [x] **20. Persistent header cache.** Reuse scanned system headers across
      invocations. Detect header changes and evaluate directives in each
      translation unit's macro environment.
      [Measurements](#persistent-header-cache).
- [x] **21. Code generation fast paths.** Reduce the time it takes to
      emit machine code for common expressions.
      [Measurements](#code-generation-fast-paths).
- [x] **22. C11 compatibility.** Address remaining language and ABI gaps.
      Test calls between kqcc and gcc in both directions.
- [x] **23. More real programs.** Try building and testing Git, Redis and
      BusyBox. [Results and remaining blockers](#git-redis-and-busybox).

### Building Git and improving compilation speed

The first target is to compile all 406 C files for the unmodified Git
2.49.0 executable and link it with kqcc. Use the [step 23 build options
and smoke tests](#git-redis-and-busybox) throughout.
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
      benchmarks](README.md#compilation-benchmarks) against gcc, clang and tcc.
      Profile the closest remaining loss and publish the
      [breakdown](#step-28-profiles).
- [x] **29. Faster clean builds.** Reduce the largest measured cost from
      step 28. Compare all five medians before and after the change,
      verify the programs and report progress towards three wins over tcc.
      [Measurements](#faster-clean-builds).

### More of BusyBox and Redis

Start from the [step 23 results](#git-redis-and-busybox).
Rerun the affected build after each step. Record the first error per
rejected file and which objects the smoke tests exercise.

- [x] **30. BusyBox and glibc macros.** Resolve the conflicting
      `__attribute__` definitions without losing diagnostics for incompatible
      macros or silently discarding attributes that change layout.
      [Build results](#git-redis-and-busybox).
- [x] **31. High-bit enumerators.** Match gcc's integer types and values
      for the flags in BusyBox and `<sys/epoll.h>`. Test promotions,
      comparisons and calls across object files.
      [Build results](#git-redis-and-busybox).
- [x] **32. BusyBox applets.** Compile the implementations of `test` and
      `sort` with kqcc. Require those objects in the mixed build and
      compare exit status and output on successful and failing commands.
      [Build results](#git-redis-and-busybox).
- [x] **33. Redis atomics.** Implement the integer atomic operations and
      memory orders used by `atomicvar.h`. Test with multiple threads
      and reject unsupported atomic types and operations.
      [Build results](#git-redis-and-busybox).
- [x] **34. Extended precision.** Support x86-64 `long double` arithmetic,
      conversions and the System V ABI. Check fixed and variadic calls
      with gcc in both directions and retry the files blocked by `util.h`.
      [Build results](#git-redis-and-busybox).
- [x] **35. Linux interfaces for Redis.** Handle `__builtin_clzl` in
      `dict.c` and the statement expression in `CPU_SET`. Verify the
      packed layout of `struct epoll_event` against gcc and test event
      delivery through `epoll_wait`.
      [Build results](#git-redis-and-busybox).
- [x] **36. Redis server tests.** Require kqcc to compile the server,
      dictionary and event loop. Compare commands and database reloads
      with the gcc build over a private Unix socket. Report any remaining
      gcc objects and why they are needed.
      [Build results](#git-redis-and-busybox).

### Compiling all of Redis and BusyBox

Keep the [step 36 sources, build options and tests](#git-redis-and-busybox).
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
      time and peak memory, and refresh the [five serial benchmarks](README.md#compilation-benchmarks).

### Faster clean and incremental builds

Beat tcc on at least three of the [five serial benchmarks](README.md#compilation-benchmarks)
with caching off. Keep the wins on Return 42 and the 3,000-function input
and stay ahead of `gcc -O0` and `clang -O0` on all five inputs.
Start with stdio. At step 49 it took 1.412 ms against tcc's 0.923 ms.
Closing that 0.489 ms gap takes more than the entire scan time measured
in [step 29](#faster-clean-builds).

For Git, Redis and BusyBox, aim to cut median time by at least 25% on
unchanged rebuilds and 20% after editing one source, compared with a
clean build of the same inputs on each project. After a shared-header
edit, take at most 5% longer than a clean build. In
[step 49](#step-49-measurements), a header edit changed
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
      [Measurements](#step-50-measurements).
- [x] **51. Account for the stdio gap.** Profile startup, header lookup
      and reads, scanning, directives, macro expansion, declaration
      handling and object writing. Check which costs also show up on
      Lua and SQLite. Rank them by time saved in trial builds.
      [Profiles and trials](#step-51-profiles).
- [x] **52. Reduce header processing time.** Tackle the largest measured
      cost first. Test whether ordinary header lines can reach the parser
      with fewer copies or repeated checks. Compare preprocessed output,
      diagnostics and objects before and after each change.
      [Measurements](#step-52-header-processing).
- [x] **53. Check progress against tcc.** Rerun all five inputs after
      each improvement. Profile the largest remaining cost and try a
      second independent change. Publish the win count, remaining gaps
      and any regressions. Use the same headers and flags throughout.
      [Measurements](#step-53-benchmarks).
- [x] **54. Find the cost of a cache hit.** Measure input validation,
      cache reads and writes, preprocessing, parsing and object emission
      on the three large projects. Explain where time goes even when
      most functions are reused. Break down misses by reason.
      [Cache profiles](#step-54-cache-profiles).
- [x] **55. Validate whole-file reuse.** Record the compiler version
      and build identity, effective options, source and header contents
      and include resolutions for each object. Check reuse decisions
      against clean builds before enabling them. Test same-size edits
      with unchanged timestamps, new headers earlier in the search path,
      changed macros and time-dependent builtins.
      [Validation results](#step-55-whole-file-validation).
- [x] **56. Skip unchanged files.** Restore the complete object when
      all inputs match. Replay diagnostics exactly or recompile. Fall
      back to the existing compiler on a miss or damaged entry. Test
      missing output files, interrupted writes and concurrent workers.
      Measure unchanged and one-source rebuilds on all three projects.
      [Results](#step-56-object-restoration).
- [x] **57. Reduce the cost of header edits.** For files that miss the
      whole-object cache, use the step 54 profile to cut repeated work.
      Compare files recompiled with objects that actually changed.
      Test edits to macros, record layouts and inline functions. Report
      the cost of checking and replacing entries when almost all change.
      [Results](#step-57-header-edits).
- [x] **58. Verify both speed goals.** Repeat step 50 twice on the same
      machine. Count a tcc win only if kqcc has a lower median in both
      runs. Report each rebuild target separately, including cache
      population time, disk use and peak memory. Run `cargo test`, the
      five program checks and the Git, Redis and BusyBox comparisons.
      Publish the results and list any missed targets.
      [Results](#step-58-speed-goals).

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
      [Results](#step-59-kq-ripple).
- [x] **60. KQ Capsule.** Extend the [function cache](src/codegen/cache.rs)
      to store each function's dependencies with its machine code and
      relocations. Use Ripple to identify candidates after a whole-file
      cache miss. Validate the body and dependencies, then bind references
      to the current symbols. Recompile if any check fails. Test an
      unrelated declaration inserted before a function, a changed field
      offset and a changed calling convention.
      [Results](#step-60-kq-capsule).
- [x] **61. KQ Replay.** Start with a header whose tokens are already on
      [KQ Header Tape](src/preprocess/tape.rs). Record the effects of
      preprocessing and parsing it, including macro changes and declarations.
      Replay them only when the header, include resolutions and relevant
      compiler state still match. Otherwise process the header normally.
      Test different macro definitions, include order, shadowed names
      and warnings. Compare the time saved with the cost of validation.
      [Results](#step-61-kq-replay).

### Faster incremental compilation

- [x] **62. Establish reproducible baselines.** Repeat the
      [step 50 protocol](#step-50-measurements) twice
      on the same machine. Run the five serial benchmarks and the Git,
      Redis and BusyBox rebuilds separately to limit interference.
      Record the commit, toolchains, CPU, commands, medians and ranges.
      Collect peak memory, cache size and reuse counts in separate
      profiling runs. Compare with [step 58](#step-58-speed-goals).
      [Results](#step-62-reproducible-baselines).
- [x] **63. Reduce cache size.** Measure how much space duplicate header
      contents take in whole-object records. Share identical contents
      while preserving exact input checks. Test missing and damaged
      entries and compare disk use, population time and rebuild time.
      [Results](#step-63-shared-header-contents).
- [x] **64. Extend KQ Capsule.** Handle multiple independent declaration
      changes before a function. Rebind references to current symbols
      and fall back to parsing when a dependency cannot be validated.
      Test insertions, removals, shadowing and changes to record layouts.
      [Results](#step-64-multiple-declaration-edits).
- [x] **65. Extend KQ Replay.** Support guarded and nested headers.
      Check include resolution, macro state and scope before replay.
      Compare warnings and source locations with normal processing
      across different include orders and worker counts.
      [Results](#step-65-guarded-and-nested-headers).
- [x] **66. Skip unnecessary parsing after header edits.** Use
      [KQ Ripple](#step-59-kq-ripple) to identify
      functions reparsed after shared-header edits. Reduce that work
      and measure the cost of checking dependencies on each project.
      [Results](#step-66-parsing-after-header-edits).
- [x] **67. Verify incremental performance.** Repeat the step 62 rebuilds.
      On each project, aim for at least 25% less time unchanged and 20%
      less after a single-source edit. Keep a shared-header rebuild
      within 5% of clean build time. Report each target in both runs
      and compare object bytes and diagnostics with clean builds.
      [Results](#step-67-incremental-verification).

### Competing with tcc

- [x] **68. Reduce startup and filesystem overhead.** Profile Return 42
      and stdio with caching off. Measure the effect of changes to
      startup, file access and output replacement. Preserve input
      protection and existing outputs on failed writes.
      [Results](#step-68-startup-and-output-replacement).
- [x] **69. Speed up system headers.** Use the
      [stdio profiler](tools/profile_stdio.py) to locate repeated work
      in header lookup, scanning, macro expansion and declaration
      filtering. Check the effect on stdio, Lua and SQLite.
      [Results](#step-69-system-header-processing).
- [x] **70. Speed up parsing and machine-code generation.** Profile
      the generated 3,000-function program and real sources separately.
      Reduce the largest measured costs and check generated programs
      against gcc, including mixed-object calling conventions.
      [Results](#step-70-integer-expressions).
- [x] **71. Repeat the five serial benchmarks.** Use one process per
      source with caching off. Count a win only when kqcc beats tcc
      in both runs. Aim for three wins including Return 42 and the
      generated program, and stay ahead of gcc and clang at `-O0`
      on all five inputs. Verify the programs and publish the results.
      [Results](#step-71-serial-verification).

### First public release

- [x] **72. Improve GCC command-line and Makefile compatibility.**
      Try `CC=kqcc` with existing Makefiles. Prioritise options that
      block real builds, test their behaviour against gcc and document
      unsupported flags and any remaining build adjustments.
      [Results](#step-72-makefile-compatibility).
- [x] **73. Improve diagnostics and compatibility coverage.** Test
      additional real-world C projects. Reduce failures to regression
      tests and check the messages and source locations for unsupported
      input. Update the compatibility notes with verified build results.
      [Results](#step-73-compression-programs-and-diagnostics).
- [x] **74. Automate release builds.** Build downloadable x86-64 Linux
      binaries from a tagged revision. Package the licence and checksums,
      then test the packaged compiler on a clean system.
      [Results](#step-74-tagged-release-builds).
- [x] **75. Publish v0.1.0.** Run the release checks, publish the
      binaries and document installation, supported C features, known
      limitations and measured performance, including any missed goals.
      [Results](#step-75-release-verification).

### Steps for v0.2.0

- [x] **76. Establish v0.1.0 baselines.** Build the `v0.1.0` tag and repeat
      the [step 62 procedure](#step-62-reproducible-baselines)
      twice on the same machine. Record the toolchains, commands, timing
      ranges, memory, cache sizes and reuse counts for later comparisons.
      [Results](#step-76-release-baselines).
- [x] **77. Profile incremental builds.** Separate cache validation,
      preprocessing and disk I/O costs for Git, Redis and BusyBox.
      Identify where shared-header edits cost more than clean builds.
      [Results](#step-77-incremental-profiles).
- [x] **78. Reduce redundant header reads.** Reuse file contents and
      lookup results where safe. Test edits, replaced files and changes
      in include search order against clean builds.
      [Results](#step-78-header-reads).
- [x] **79. Extend KQ Replay.** Use the profiles to choose more complex
      headers to replay. Check macro state, include order, scope and
      diagnostics before enabling each case.
      [Results](#step-79-kq-replay).
- [x] **80. Extend KQ Capsule.** Reuse more function bodies across
      declaration changes. Reparse when a type, layout or symbol
      dependency cannot be validated.
      [Results](#step-80-declaration-dependencies).
- [x] **81. Restore objects with `-MMD`.** Save enough information to
      regenerate Make dependencies on cache hits. Check header edits,
      missing dependency files and changes to output names and targets.
      [Results](#step-81-restored-dependency-files).
- [x] **82. Manage cache size.** Report disk usage and reuse, add a
      configurable size limit and safely remove unused entries. Test
      cleanup with shared headers and concurrent builds.
      [Results](#step-82-cache-size).
- [x] **84. Profile startup and allocation.** Measure startup time,
      allocation counts and compiler binary size. Separate fixed costs
      from work that grows with the input.
      [Results](#step-84-startup-and-allocation).
- [x] **90. Expand GCC command-line compatibility.** Prioritise options
      blocking upstream builds. Document and test their effects and
      reject unsupported combinations.
      [Results](#step-90-gcc-command-lines).
- [x] **93. Add basic DWARF line information with `-g`.** Verify source
      breakpoints and line stepping in GDB across multiple source files.
      [Results](#step-93-line-information-with--g).
- [x] **94. Improve C11 compatibility.** Enforce type qualifiers, starting
      with writes through `const`-qualified lvalues. Test accepted and
      rejected cases against gcc and clang.
      [Results](#step-94-type-qualifiers).
- [x] **91. Add warnings and initial `-Wall` support.** Document the
      warnings enabled by the group. Test both valid and suspect code
      and check warning output on cache hits.
      [Results](#step-91-warnings).
- [x] **92. Improve diagnostics.** Add source ranges, optional colour
      and clearer explanations. Keep plain output usable in build logs.
      [Results](#step-92-clearer-diagnostics).
- [x] **95. Extend GNU C support.** Reduce real build failures to small
      test cases and implement the extensions that unblock those builds.
      [Results](#step-95-gnu-c-support).
- [x] **96. Test upstream Makefiles.** Try curl, nginx, Git, Redis,
      BusyBox and CPython. Record build and test results, required
      adjustments and remaining blockers for each project.
      [Results](#step-96-upstream-makefiles).
- [x] **97. Expand differential testing.** Compare 10,000 generated
      programs with gcc and clang. Record failing seeds and reduce
      discrepancies to regression tests.
      [Results](#step-97-10000-random-programs).
- [x] **98. Audit cache correctness and compiler stability.** Exercise
      invalidation, damaged caches, concurrent builds and malformed
      inputs in debug and release builds.
      [Results](#step-98-cache-and-stability-audit).
- [x] **85. Speed up system headers and macro expansion.** Measure
      improvements on the stdio, Lua and SQLite workloads. Check
      expanded tokens and source locations.
      [Results](#step-85-headers-and-macros).
- [x] **86. Reduce lexer and parser overhead.** Profile large translation
      units, including SQLite and the 3,000-function program. Check
      parsing time, peak memory and diagnostics.
      [Results](#step-86-lexer-and-parser).
- [x] **87. Speed up machine-code emission.** Reduce the cost of common
      operations and verify generated programs and mixed gcc objects.
      [Results](#step-87-machine-code).
- [x] **88. Reduce ELF and linker overhead.** Measure object writing
      and linking separately. Check relocations, archive resolution
      and dynamic imports.
      [Results](#step-88-objects-and-linking).
- [x] **89. Repeat the five serial benchmarks.** Use one process per
      source with caching off. Aim to beat tcc on Return 42, stdio and
      the generated program in both runs. Stay ahead of gcc and clang
      at `-O0` on all five inputs and verify every program.
      [Results](#step-89-serial-benchmarks).
- [x] **83. Verify incremental performance.** Repeat the step 76 rebuilds
      twice. Compared with clean builds, aim to save at least 85% of
      elapsed time on unchanged builds and 80% after a single-source
      edit. Keep shared-header rebuilds within 5% of clean time. Compare
      object bytes, diagnostics and dependency files with clean builds.
      [Results](#step-83-incremental-builds).
- [x] **99. Review performance and regressions.** Repeat the step 76
      comparisons, run the full suite and review changes since v0.1.0.
      Publish results for every [performance goal](TODO.md#open-performance-goals).
      [Results](#step-99-performance-review).
- [x] **100. Publish v0.2.0.** Update the documentation and changelog,
      automate publication of the tagged binary and checksum, and test
      installation from the public download on clean systems.
      [Results](#step-100-release).

## Measurements and results

#### Git, Redis and BusyBox

The large-program tests build three main executables. Use freshly unpacked
[Git 2.49.0](https://www.kernel.org/pub/software/scm/git/git-2.49.0.tar.xz),
[Redis 7.2.7](https://download.redis.io/releases/redis-7.2.7.tar.gz) and
[BusyBox 1.37.0](https://busybox.net/downloads/busybox-1.37.0.tar.bz2).
The builds need the usual GNU build tools, Perl, Python 3, Linux headers
and zlib development files. The script runs the upstream makefiles in
temporary copies and leaves the supplied trees untouched.

```sh
cargo build --release
tools/large_programs.py -j16 git-2.49.0 redis-7.2.7 busybox-1.37.0
```

On x86-64 Linux with gcc 16.2.1, glibc 2.44 and Linux 7.1 headers,
all three executables matched the gcc reference. Counts exclude host
tools and assembly. The four Redis archives are counted separately.

| Target | Compiled by kqcc | Kept from gcc | Smoke tests |
|---|---:|---:|---|
| Git | 406/406 | 0 | Initialise a repository, stage a file, write a tree, diff, status, pack and read back a tree and blob |
| Redis server | 93/93 | 0 | Six upstream tests, threaded clients, Lua scripts and four database reloads |
| Redis libraries | 44/44 | 0 | Archive contents, commands and scripting |
| BusyBox | 571/571 | 0 | 402 applet names, shell pipelines, binary checksums, archives, searches and failure cases |

[`large_programs.py`](tools/large_programs.py) builds with gcc first,
recording the arguments for each object. It runs `kqcc -c` with the
project's include paths and macro definitions, then replaces each object
that compiled successfully. The upstream build tools recreate archives.
kqcc links all three executables with an empty `PATH`.

For incremental measurements, choose one option per invocation of
`tools/large_programs.py`. Each uses the [same edits](tools/rebuilds.py)
and compares objects with clean builds.

| Option | Purpose |
|---|---|
| [`--measure`](#step-50-measurements) | Time clean builds, cache population, unchanged builds and both edits. Collect memory and cache size separately. |
| [`--profile-cache`](#step-54-cache-profiles) | Sum stage times and reuse counters and compare diagnostics with clean builds. |
| [`--profile-ripple`](#step-59-kq-ripple) | Run the cache profile with tracing, check output changes and require a report for the Redis macro edit. |

The script reports the first error per rejected source, grouping identical
diagnostics and listing the affected files for errors in headers.
The script requires every target C object from kqcc. A crash,
timeout, missing required kqcc object, unexpected recompilation by gcc,
failed command or difference in output fails the check. The smoke tests
exercise only a subset of each project.

- **Git** builds the `git` target without curl, expat, OpenSSL, gettext
  or `alloca`. Linux's `__struct_group` macro uses a named variadic
  parameter and `kwset.c` uses `register` parameters. Step 23 added both
  forms and compiled 391 files. With `_FILE_OFFSET_BITS=64`,
  glibc's fallback macros changed the struct tags used by `readdir` in
  14 files and `getrlimit` in `packfile.c`. Step 24 imports the original
  prototypes and records the redirected symbols separately. The
  [linker test](tests/suite.rs) checks the symbol names with and without
  the flag and compares directory reads and resource limits with gcc
  through both linkers.

  Step 24 compiled 405 files. The last file, `builtin/gc.c`, declares
  a `struct sysinfo` to read the amount of RAM. Step 25 accepts the
  zero-length array at the end of that struct. With the installed
  Linux headers, [the layout test](tests/run/sysinfo.c) found the same
  size (112 bytes), alignment (8 bytes) and offset of `_f` (108 bytes)
  as gcc. It also calls `sysinfo` through glibc. The Git build now keeps
  the original header and checks that `HAVE_SYSINFO` is enabled.

  Step 26 added static archives. Step 27 links the Git objects with
  `libgit.a xdiff/lib.a reftable/libreftable.a libgit.a -lz`, keeping
  the order from the reference link. On glibc 2.34 or newer, libc
  supplies Git's thread and clock functions. The script runs the final
  kqcc link with an empty `PATH`.

  Both builds pack the tree and blob with `git pack-objects`. After
  `git prune-packed`, the script checks that the loose copies are gone.
  It compares tree and pack IDs, the tree listing and the file contents
  read from the pack.
- **Redis** uses libc allocation, disables systemd and enables
  `REDIS_TEST`. The six upstream tests run inside `redis-server` without
  starting a service. The command tests use a private Unix socket with
  TCP disabled. Defining `__linux` makes `setproctitle.c` emit its
  Linux implementation. In step 27, kqcc compiled 24 files. Another 59
  stopped at missing atomics and seven at `long double` in `util.h`.
  The other three needed the `EPOLLIN` enum from `<sys/epoll.h>`,
  `__builtin_clzl` and a GNU statement expression in `CPU_SET`.

  In steps 30–32 the first error in 66 files is the packed record at
  `sds.h:47:8`. The old fallback macro erased the attribute. This accounts
  for one fewer kqcc object, `syscheck.o`. The other four first errors
  are missing atomics at `atomicvar.h:155:1`, incomplete `struct epoll_event`
  at `ae_epoll.c:43:29`, undeclared `__builtin_clzl` at `dict.c:1435:29`
  and the statement expression at `setcpuaffinity.c:129:13`. The latter
  returns an unsigned long, outside the `int` subset used by BusyBox.

  Step 31 imports [the event flags](tests/run/enum_epoll.c) from
  `<sys/epoll.h>`, including `EPOLLET = 1u << 31`. The packed event
  record still blocks `ae_epoll.c`. GDB breakpoints on the kqcc objects'
  external functions confirmed that the four tests called code in
  `sha1.o`, `crc64.o`, `endianconv.o` and `zipmap.o`. The CRC64 test
  also called the table initialisation and checksum functions in `crcspeed.o`.

  Step 33 selects the GNU builtins in `atomicvar.h` by defining
  `__ATOMIC_RELAXED` and `__ATOMIC_SEQ_CST`. kqcc keeps
  `__STDC_NO_ATOMICS__` defined because it lacks C11 atomic types.
  The [counter tests](tests/run/atomic_counters.c) cover all five
  builtins. A [four-thread test](tests/run/atomic_threads.c) checks
  the sums of old and new counter values. In the [ordering test](tests/run/atomic_seq_cst.c),
  two threads each set a flag and read the other flag. Sequential
  consistency requires at least one thread to see the other's store.

  The mixed build now requires `zmalloc.o` from kqcc. GDB breakpoints
  confirmed the same calls into the five objects above. Both `zipmap`
  and `zmalloc` also called `zmalloc`, `zrealloc` and `zfree` in
  `zmalloc.o`. The allocator test called `zmalloc_used_memory` and
  reported the same byte counts as gcc, from zero to 136 after allocation,
  456 after resizing and zero after freeing.

  Step 34 retried the seven sources that stopped at `util.h:73:43` in
  step 27. All seven (`anet.c`, `listpack.c`, `quicklist.c`, `rio.c`,
  `sds.c`, `util.c` and `ziplist.c`) stopped at the packed record in
  `sds.h`, which `util.h` includes before declaring `string2ld`.
  The five smoke tests exercised the same six kqcc objects as in step 33.
  The [mixed-object tests](tests/suite.rs) separately check `long double`
  parameters, results, record layouts and sharing a `va_list` between
  gcc and kqcc in both directions through both linkers.

  Step 35 accepts the packed records in `sds.h` and `<sys/epoll.h>`.
  Both compilers give `struct epoll_event` size 12, alignment 1 and
  offsets 0 and 4 for `events` and `data`. The [kernel test](tests/run/epoll_wait.c)
  registers two pipes and checks both 64-bit tags in one `epoll_wait`
  result. The [mixed-object tests](tests/suite.rs) pass events by value
  as fixed arguments, variadic arguments and return values.

  Step 35 required `ae.o`, `dict.o` and `setcpuaffinity.o` from
  kqcc. The first five smoke tests hit the same six kqcc objects as in
  step 34. GDB breakpoints on external functions showed that the new
  `redis-server test dict` run called into `dict.o`, `zmalloc.o`,
  `siphash.o` and `mt19937-64.o`. The script compares all seven lines
  for 5,000 items, ignoring only elapsed milliseconds.

  None of these commands entered `ae.o` or `setcpuaffinity.o`. A separate
  local check linked those objects with `anet.o`, `monotonic.o` and
  `zmalloc.o` from kqcc. Two readable pipes triggered both callbacks in
  one call to `aeProcessEvents`. Wrapping `sched_setaffinity` at link time
  confirmed that `0,63-67:2` selected exactly CPUs 0, 63, 65 and 67.
  The [CPU mask test](tests/run/cpu_set.c) also checks the high bit,
  out-of-range indices and single evaluation of the argument.

  Five files needed variable-length arrays. The sixth stopped at the
  UTF-8 em dash in the expansion of the `TEST` macro.

  | First error | Source |
  |---|---|
  | `cluster.c:301:14` | `char buf[length + 1]` |
  | `evict.c:148:24` | `dictEntry *samples[server.maxmemory_samples]` |
  | `listpack.c:1822:11` | Unexpected byte `0xE2` |
  | `networking.c:1811:22` | `struct iovec iov[iovmax]` |
  | `quicklist.c:2021:23` | `long long runtime[option_count]` |
  | `server.c:3165:18` | `robj objects[argc]` |

  Step 36 requires `server.o` from kqcc too. Variable-length arrays and
  UTF-8 strings resolved all six errors above. Only `networking.o` still
  comes from gcc. At `networking.c:4152:31` kqcc reports
  `expected a packed record attribute, found 'aligned'`. The
  `threads_pending` struct requests 64-byte alignment with
  `aligned(CACHE_LINE_SIZE)`.

  The script starts each server in a temporary directory with `--port 0`,
  a mode 0700 Unix socket and automatic saves disabled. It compares
  replies for binary strings, a 64-bit counter, a hash with UTF-8 text,
  a list, a sorted set, deletion, missing keys and a wrong-type error.
  Each server writes a snapshot with `SAVE` and exits with `SHUTDOWN NOSAVE`.
  Both builds then load each snapshot and repeat the reads. All four
  combinations returned the original values and database size.

  The upstream tests also entered `server.o` at `main` and
  `getTestProcByName`. In separate command and reload runs, GDB hit
  `aeMain`, `aeProcessEvents`, `processCommand`, dictionary operations,
  `rdbSave` and `rdbLoadObject`. Breakpoints on external functions recorded
  calls in at least these 64 kqcc objects (names without `.o`).

  ```text
  acl adlist ae anet aof bio blocked childinfo cluster config connection
  crc64 crcspeed db debug defrag dict endianconv eval evict expire
  function_lua functions latency lazyfree listpack localtime logreqres
  lzf_c module monotonic mt19937-64 multi notify object pubsub quicklist
  rax rdb release replication rio script script_lua sds server
  setcpuaffinity setproctitle sha256 siphash slowlog socket strl syscheck
  t_hash t_list t_string t_zset timeout tls tracking unix util zmalloc
  ```

  GDB lost track of threads during shutdown after both traces reached
  `closeListeningSockets`. The script checks clean exits separately
  without the debugger.

- **BusyBox** uses `defconfig` with signed `char` and the `tc` applet
  disabled. Even gcc failed to build `tc` because these Linux headers
  lack its CBQ definitions. A temporary C file includes the generated
  `autoconf.h` before each source to reproduce gcc's `-include`.
  Before step 30, 512 files stopped at conflicting definitions of
  `__attribute__` and 55 at an enumerator. BusyBox's `platform.h` calls
  the unused parameter `x` and glibc's `sys/cdefs.h` calls it `xyz`.
  Only empty, non-variadic definitions of this macro with one parameter
  can differ in that way. Predefining `__restrict` as `restrict` matches
  glibc and keeps BusyBox from installing an empty fallback.

  Step 30 added `libbb/makedev.o` to the four required pointer objects.
  All 566 rejected sources stopped at `include/libbb.h:507:2` on
  `FILEUTILS_IGNORE_CHMOD_ERR = 1 << 31`.

  Step 31 accepted [the signed flag](tests/run/enum_signed_flag.c) as
  `-2147483648`. All 566 files then stopped at `include/libbb.h:2157:41`,
  where `ALIGN1` on `bb_uuenc_tbl_base64` expands to `__attribute__((aligned(1)))`.

  Step 32 supports [aligned arrays](tests/run/array_alignment_attribute.c),
  the [compiler barrier](tests/run/asm_memory_barrier.c) in `INIT_S` and
  the [statement expression](tests/run/statement_expression.c) in `isspace`.
  The width checks in `xatonum.h` and `STORE_LE` need no link-time
  definition of the [unreachable fallback](tests/run/constant_branch_linkage.c).
  Removing the temporary C files before linking keeps Kbuild from
  regenerating `NUM_APPLETS.h` and recompiling objects with gcc.

  Step 32 required both `coreutils/test.o` and `coreutils/sort.o`
  from kqcc and compared exit status, stdout and stderr for nine commands.
  The four `test` cases check true and false comparisons, an existing file
  and an invalid number. The four `sort` cases check alphabetical order,
  numeric order by the second field, unsorted input with `-c` and a missing
  file. The `ash` command runs `test` before printing an arithmetic result.

  Step 34 also requires `coreutils/od.o` from kqcc. The tenth command,
  `od -t fL`, reads two 16-byte values, 1 + 2⁻⁶⁰ and 2¹²⁰⁰⁰. Both
  builds printed the same output, including `2.290593203500326e+3612`.

  GDB access watchpoints on the mixed `busybox_unstripped` showed that
  all ten commands use `bb_errno` from `libbb/ptr_to_globals.o`.
  Both `test` and `ash` access `coreutils/test_ptr_hack.o`, and `ash`
  accesses all three pointers in `shell/ash_ptr_hack.o`. None accessed
  `libbb/lineedit_ptr_hack.o` or hit a breakpoint at `bb_makedev`.
  The [macro test](tests/run/pp_busybox_macros.c) separately checks
  the device-number round trip through glibc.

  Breakpoints on external functions in kqcc objects hit `test_main` five
  times, `sort_main` four times and `od_main` once. The runs also
  entered `coreutils/echo.o`, `shell/shell_common.o` and these objects
  under `libbb/` (names without `.o`).

  ```text
  compare_string_array  endofname     fclose_nonstdin  fflush_stdout_and_exit
  full_write            get_last_path_component        get_line_from_file
  llist                 perror_msg    safe_strncpy     safe_write
  signals               skip_whitespace                verror_msg
  wfopen                wfopen_input  xfunc_die        xfuncs
  xrealloc_vector
  ```

  Step 35 added 26 kqcc objects. Step 36 added eight more, seven with
  variable-length arrays and `miscutils/tree.c` with UTF-8 strings.
  The ten commands reached the same functions and data listed above
  in both steps. The 103 sources still built by
  gcc break down by first diagnostic as follows.

  | Files | First error |
  |---:|---|
  | 7 | Packed attributes on individual fields |
  | 26 | Alignment specified with `sizeof` or `__alignof__` |
  | 13 | Increased alignment on the external array at `networking/udhcp/common.h:18:40` |
  | 3 | Alignment attributes on other declarations |
  | 12 | Incomplete object types |
  | 13 | Expected an expression at `if` |
  | 9 | Undeclared byte swap functions |
  | 5 | Macro redefinitions or argument counts |
  | 4 | Calls to `alloca`, which glibc declares but cannot supply at link time |
  | 3 | Expected an expression at `:` |
  | 1 | Unsupported declaration in a statement expression |
  | 2 | Incompatible conversions |
  | 5 | One each for `typeof`, `prioritynames`, a flexible member initialiser, a return value in a void function and a prefixed literal |

#### Step 37

All 93 Redis server sources compiled. The new `networking.o` provides
the client I/O threads. The [layout test](tests/run/record_alignment.c)
gave size, alignment and stride 64 and addresses divisible by 64 for
both initialized and zero-filled arrays. The real `io_threads_pending`
symbol occupies 8,192 bytes at a multiple of 64. Both builds passed the
six upstream tests, socket commands and four RDB reloads. Sixteen clients
queued three batches of PINGs with two I/O threads enabled. Both threaded
read and write counters increased. At this step gcc still built the
bundled libraries.

#### Steps 38–45

The [BusyBox build log](BUSYBOX.md) records new objects, test coverage
and first diagnostics by source. Step 38 compiled 501 of 571 files.
Step 45 verified all 571 link inputs, compared 402 applet names and
checked shell pipelines, file searches and gzip-compressed tar round trips.

#### Step 46

All 44 bundled C files compiled. The script records each compiler invocation,
prints the source names and rebuilds each archive in its original member
order. It compares the bytes of all members with the new objects.

| Archive | C members |
|---|---:|
| libhiredis.a | 7 |
| liblua.a | 35 |
| libhdrhistogram.a | 1 |
| libfpconv.a | 1 |

The Lua build uses GNU mode's `-U__STRICT_ANSI__` to avoid a second
definition of `LUA_ANSI` in luaconf.h. The histogram implementation uses
64-bit compare-exchange and leading zero counts. The [threaded test](tests/run/compare_exchange.c)
also checks replacement of the expected value on failure. Redis ran
Lua SET and GET scripts plus bit operations and JSON encoding. The reads
matched before saving and in all four reloads.

#### Step 47

The test replays the Redis link with an empty `PATH`. All 93 server
objects precede the hiredis, Lua, hdr_histogram and fpconv archives,
followed by `-lm`. glibc supplies the thread, clock and loading symbols.
The six upstream tests, threaded clients, Lua scripts, command replies
and four snapshot reloads matched the gcc reference.

#### Step 48

All three final links ran with an empty `PATH`. The BusyBox test reads
the final group and library order chosen by Kbuild. It recreates the
archives with the original member order and verifies their payloads.
It passes `applets/applets.o` directly for the single-object partial
link and skips empty placeholders. The final libraries were `-lm` and
`-lresolv`. The 402 names and command and file comparisons matched.
The [linker tests](tests/suite.rs) also compare cyclic archive references
with gcc and verify that searches stop at the group boundary.

#### Step 49 measurements

Step 49 used a single pass with `--stats` enabled. For the current
protocol see [step 50](#step-50-measurements).

```sh
cargo build --release
tools/large_programs.py -j16 --measure git-2.49.0 redis-7.2.7 busybox-1.37.0
```

Each cell gives wall time in seconds and peak resident memory in MiB
for one pass on the [benchmark machine](README.md#earlier-serial-benchmarks).
The initial build uses up to 16 jobs. Each measured pass runs one
`kqcc --stats -c` process at a time for every target C file, including
the 44 Redis library files. Time sums the invocations, including startup,
cache access and object writes. Memory is the largest peak reported by a
single compiler process. Configuration, archive creation, linking and
verification are outside the timer.

| Target | Clean | Populate cache | Unchanged | One source | Shared header |
|---|---:|---:|---:|---:|---:|
| Git (406) | 6.437 / 11.09 | 6.633 / 13.71 | 6.503 / 14.42 | 6.402 / 14.46 | 6.547 / 14.36 |
| Redis (137) | 1.506 / 11.60 | 1.574 / 13.86 | 1.522 / 14.34 | 1.526 / 14.11 | 1.534 / 14.27 |
| BusyBox (571) | 9.091 / 26.80 | 9.329 / 29.46 | 9.244 / 30.59 | 9.201 / 29.92 | 9.228 / 30.84 |

The clean pass disables the cache. The second pass starts with an empty
`--incremental` directory. The unchanged pass reused 67,001 functions in
Git, 7,957 in Redis and 18,439 in BusyBox. It took slightly longer and
used more memory than the clean pass in each case.

[The edits](tools/rebuilds.py) run in temporary copies. Each source edit
changed one object. The tool restores the source and refreshes its cache
before the header edit. Every incremental object matched a separate
clean compilation of the same inputs byte for byte.

| Target | Source | Shared header | Objects changed by header |
|---|---|---|---:|
| Git | `git.c` | `git-compat-util.h` | 406 |
| Redis | `server.c` | `server.h` | 4 |
| BusyBox | `shell/ash.c` | `include/libbb.h` | 566 |

The five [serial benchmarks](README.md#earlier-serial-benchmarks) used
the CPU 4 command below. Each cell gives the median and range of eight
runs in milliseconds. All output and cross-build checks passed.

| Input | kqcc | gcc -O0 | clang -O0 | tcc |
|---|---:|---:|---:|---:|
| Return 42 | 0.380 (0.375–0.402) | 4.845 (4.819–4.998) | 6.079 (6.056–6.498) | 0.481 (0.461–0.490) |
| stdio | 1.412 (1.397–1.417) | 6.122 (6.094–6.159) | 7.154 (7.116–7.275) | 0.923 (0.917–0.944) |
| Generated 3,000 | 102.885 (102.299–103.705) | 5994.817 (5983.644–6030.872) | 1301.087 (1297.625–1308.050) | 105.701 (105.206–106.477) |
| Lua | 170.249 (170.087–171.298) | 765.826 (764.867–767.079) | 456.284 (454.176–457.796) | 72.082 (71.974–72.174) |
| SQLite | 107.737 (107.299–107.923) | 1883.303 (1878.957–1890.072) | 496.144 (494.183–497.197) | 52.080 (51.708–52.349) |

#### Step 50 measurements

Use fresh copies of the [three releases](#git-redis-and-busybox).
Choose an available CPU for the serial runs. On an otherwise idle machine,
run the following commands in order.

```sh
cargo build --release
taskset -c 4 tools/benchmark.py --runs 8 \
    --lua-src lua-5.4.8/src --sqlite-src sqlite-amalgamation-3500400
taskset -c 4 tools/large_programs.py -j2 --measure git-2.49.0 redis-7.2.7 busybox-1.37.0
```

For each project, [rebuilds.py](tools/rebuilds.py) warms up all five
cases once, then rotates the starting case by one position in each of
eight timed rounds. Each sample sums the wall times of serial `kqcc -c`
invocations, one per source, including startup and object writes.
The timer excludes configuration, edits, cache setup, object comparisons,
linking and smoke tests. The `-j` setting applies only to initial builds.

- **Clean** disables incremental compilation.
- **Populate** starts with no cache. The warm-up saves a snapshot.
- **Unchanged**, **source edit** and **header edit** each start from a
  fresh copy of that snapshot. The script restores the original contents
  and timestamps after each edit.

The script checks every object byte for byte against a clean build of
the same inputs, including the two edited versions. A separate pass with
`--stats` reports the highest peak RSS of any one compiler process,
the sum of cache file sizes after the build and the total number of
functions reused. The timed commands omit `--stats`.

The step 50 run used a shared AMD EPYC 9V74 Linux 6.18.64 VM with
Python 3.12.14, rustc 1.85.1, gcc 14.2.0, clang 19.1.7 and tcc 0.9.27.
The serial benchmark ran on logical CPU 4. A temporary copy of the
benchmark pointed tcc at its local headers with `-B` and linked its
local `libtcc1.a`. The three project checks ran concurrently on CPUs
1 (Git), 2 (Redis) and 3 (BusyBox), each with two initial build jobs.
The runs overlapped and some ranges are wide. Use these as a baseline
for this environment. Step 49 used different hardware and toolchains.

**Serial compilation.** Median (minimum–maximum) in milliseconds.
All five output checks passed, including the Lua and SQLite cross-checks.

| Input | kqcc | gcc -O0 | clang -O0 | tcc |
|---|---:|---:|---:|---:|
| Return 42 | 2.434 (1.714–11.086) | 26.721 (17.254–153.856) | 63.936 (40.745–88.447) | 2.053 (1.399–7.899) |
| stdio | 4.794 (4.492–27.785) | 26.504 (23.224–75.067) | 49.784 (43.246–91.062) | 3.628 (3.038–15.850) |
| Generated 3,000 | 297.265 (281.625–397.203) | 34391.820 (28462.097–42751.751) | 8847.183 (6997.906–12050.477) | 308.172 (268.849–714.162) |
| Lua | 799.849 (535.257–1626.360) | 3524.637 (2941.906–4017.677) | 3604.739 (2726.414–4631.967) | 294.319 (244.492–609.667) |
| SQLite | 488.974 (308.405–673.490) | 10614.426 (7931.051–12726.179) | 4296.482 (2827.646–6395.911) | 263.704 (148.182–929.030) |

kqcc had lower medians than gcc and clang on all five inputs. It beat
tcc on the generated program only. For stdio the gap was 1.166 ms.

**Rebuilds.** Median (minimum–maximum) in seconds. Each source edit
changed one object. The shared header edits changed 406 Git objects,
4 Redis objects and 566 BusyBox objects, as in step 49. All object
comparisons and smoke tests passed. The Redis smoke tests ran separately
because the first environment blocked its local Unix socket.

| Project | Clean | Populate | Unchanged | One source | Shared header |
|---|---:|---:|---:|---:|---:|
| Git (406) | 21.498 (18.528–24.838) | 24.285 (21.204–33.362) | 20.930 (19.813–27.190) | 22.647 (18.741–31.221) | 22.221 (20.521–35.379) |
| Redis (137) | 5.135 (4.608–7.169) | 6.318 (4.944–8.824) | 4.787 (4.062–13.170) | 4.808 (4.158–7.481) | 5.169 (4.868–7.164) |
| BusyBox (571) | 31.608 (27.748–37.789) | 32.881 (30.328–41.770) | 34.029 (29.094–35.529) | 30.206 (28.191–37.700) | 33.611 (29.413–50.935) |

The median unchanged rebuild took 2.6% less time for Git, 6.8% less
for Redis and 7.7% more for BusyBox than a clean build. All three
missed the 25% reduction target. The clean and unchanged ranges overlap
on each project.

**Resource use.** Each cell gives peak RSS in MiB / cache bytes /
functions reused in the separate instrumented pass.

| Project | Clean | Populate | Unchanged | One source | Shared header |
|---|---:|---:|---:|---:|---:|
| Git (406) | 9.76 / 0 / 0 | 12.90 / 150938190 / 0 | 13.31 / 150938190 / 67001 | 13.35 / 150938195 / 67000 | 13.73 / 150967016 / 66189 |
| Redis (137) | 10.95 / 0 / 0 | 12.85 / 36016826 / 0 | 13.06 / 36016826 / 7957 | 13.20 / 36016829 / 7956 | 13.07 / 36016826 / 7950 |
| BusyBox (571) | 25.15 / 0 / 0 | 26.89 / 105450844 / 0 | 27.88 / 105450844 / 18439 | 27.84 / 105450853 / 18438 | 27.83 / 106569048 / 17873 |

#### Profiling kqcc

```sh
cargo build --release
target/release/kqcc --stats -c tests/run/stdio.c -o target/stdio.o
perf stat -e cycles,instructions,branches,branch-misses,cache-misses -- \
    target/release/kqcc -c tests/run/stdio.c -o target/stdio.o
```

`--stats` prints one report to stderr after a successful build, including
with `-E`. Wall time runs from argument parsing's end through output writing.
Stage times sum elapsed work across threads, so can exceed wall time. The
indented stages are included in their parent. Preprocessing also covers
deciding whether to preprocess and preparing parser input.
The directives timer covers processing a scanned directive, including
conditional evaluation and macro definitions. It excludes nested macro
expansion, header lookup and header reads. Time spent refilling the
parser's token buffer counts towards preprocessing and is excluded
from parsing. Macro expansion
covers substitutions and argument prescans, which can include scanning
further lines of a call. System declarations include collecting candidates
and trial parsing. Files that bypass preprocessing are lexed on demand
during parsing.

Headers read and header bytes count reads of the headers themselves.
A header cache hit counts an inclusion that reuses a header already
requested in this build. With `--incremental`, a persistent header hit
counts a system header whose scanned tokens were loaded from disk.
It also counts as a read because kqcc compares the current contents.
Header read time includes the disk cache read and validation of the
compiler stamp, header bytes and checksum. An unavailable entry could
not be read. An invalid or stale entry failed validation. Header cache
write time includes checking for pending entries and encoding and
saving them once the workers finish. Includes skipped
by guards or `#pragma once` contribute to none of these counts.
Tokens scanned count source and header tokens before expansion, including
directives and repeated on-demand lookahead. Shared header tokens count
once when scanned, including tokens in branches that may be skipped.
Replaying tokens and expanding replacements do not add to the count.
Macro lookups count identifier probes during expansion (including the preliminary
scan) and definedness tests. Allocations include zeroed requests, with
reallocations reported separately. Peak RSS is the whole process's resident
high-water mark from Linux `/proc`, not just the heap.

With `--incremental`, start with the [object counters](#step-56-object-restoration).
A restored object contributes no function work. A verified hit counts
as a match, but only a restoration counts under `objects restored`.
`validation reads reused` counts header reads that the preprocessor
reused from validation.
The `whole-object validation` and `object cache write` timers separate
the checks from publishing a record. [Header replay](#step-61-kq-replay)
reports recording and validation separately. The parser can still check
a declaration normally when a name is already in scope.

`function bodies skipped` counts definitions that
needed no body parse. These also count towards `functions reused`, which
includes machine code reused after parsing. [`capsules reused`](#step-60-kq-capsule)
counts the subset skipped across an independent declaration insertion.
The parsing timer includes `function input validation`, which checks the
declaration prefix, references and source bytes or expanded body tokens. The comparison
can request new tokens. Their preprocessing time stays under preprocessing.
Recording tokens during normal parsing stays under parsing.

The function cache timer includes locating and reading the base and
update, decoding and checking them, encoding new entries and writing
them to disk. The remainder covers building and comparing resolved tree
keys, binding relocations and replaying code. Rejected snapshots count
files, including updates whose base no longer matches.

The [cache profiles](#step-54-cache-profiles) distinguish two decisions.
A body miss means kqcc must parse a definition. A code miss means kqcc
must generate fresh machine code. A parsed function can still reuse
code. Each lookup reports one reason if it fails, even when both the
update and the base contain an entry. Deferred inline definitions bypass
the body check and only need a code lookup if emitted.

Use `--stats` to locate work, not to compare compiler speeds: instrumentation
adds overhead, particularly on short lines. Run the benchmark and `perf stat`
without it. Hardware counters require permission to use Linux perf events.

#### Step 51 profiles

[profile_stdio.py](tools/profile_stdio.py) needs a release build, gcc and
tcc. The optional Lua and SQLite paths select the same files and flags
as the [serial benchmarks](CONTRIBUTING.md#compilation-benchmarks).

```sh
cargo build --release
taskset -c 4 tools/profile_stdio.py --stdio-runs 100 --runs 8 \
    --lua-src lua-5.4.8/src --sqlite-src sqlite-amalgamation-3500400
```

The first two tables time fresh processes without `--stats`. A version
query estimates the cost of starting the compiler and exiting. It does
not start kqcc's compilation worker. The stdio test includes startup,
preprocessing, compilation and object writing. Each case gets one
warm-up, then the starting compiler rotates each round. The script links
the objects with gcc and compares program output and exit status.

Pass `--trial NAME PATH` once per experimental kqcc binary to include it
in the stdio comparison. The script checks preprocessed output,
diagnostics and object bytes against kqcc before timing. A positive
saving means the trial finished sooner. The ranking uses the median
of the differences within each round, which can differ from subtracting
the medians of the two series.

The last table uses separate `--stats` builds. After one warm-up, sum each
stage across the files in a round, then take the median across rounds.

On the [step 50 VM](#step-50-measurements), the step 51 release build
on CPU 4 took 5.763 ms for stdio against tcc's 3.891 ms (medians of
100 rounds). The version queries took 1.212 and 0.995 ms respectively.
The 0.217 ms difference there accounts for little of the 1.872 ms
compile gap. Both compilers used the same system headers as in step 50.
Here tcc found its own headers through `C_INCLUDE_PATH`.

| Stage (ms) | stdio | Lua (34 files) | SQLite (2 files) |
|---|---:|---:|---:|
| Preprocessing, total | 4.226 | 431.764 | 183.740 |
| Header lookup | 0.308 | 32.491 | 4.921 |
| Header read | 0.386 | 38.239 | 5.776 |
| Line scanning and tokenisation | 0.657 | 103.943 | 61.874 |
| Directives | 0.510 | 63.410 | 10.681 |
| Macro expansion | 0.101 | 67.082 | 22.282 |
| System declarations | 0.232 | 26.469 | 4.914 |
| Parsing | 0.141 | 73.782 | 125.406 |
| Machine code | 0.009 | 4.409 | 15.050 |
| Object generation | 0.007 | 2.448 | 3.875 |
| Output write | 0.408 | 22.528 | 6.729 |

Scanning was the largest individually measured preprocessing cost on
all three inputs. Lua also spent considerable time looking up and
reading headers across 34 separate processes. On SQLite, parsing took
twice as long as scanning. The six rows below preprocessing cover only
part of that total. The timers add overhead and their medians need not
sum to the median total. With and without `--stats`, all 37 sources
matched step 50 byte for byte for `-E`, diagnostics and objects.

**Trial builds.** The comparison used eight disposable release builds
of `f302691`, each with one experiment, against the unchanged binary
from that commit. The profile tool's `compare` function ran three times
on CPU 4 with 300 rotating rounds each. Each trial matched the reference
for stdio preprocessing, diagnostics, object bytes and program behaviour.
The table ranks the median of the three paired medians. The range spans
those three medians. Faster rounds count individual wins across all runs.

| Experiment on stdio | Saved (ms) | Range (ms) | Faster rounds |
|---|---:|---:|---:|
| Read the 25 distinct headers from embedded strings, copying each on demand | 0.341 | 0.088 to 0.426 | 512/900 |
| Create a fresh object directly, skipping the temporary directory and rename | 0.305 | 0.054 to 0.345 | 496/900 |
| Compile one file on the main thread | 0.270 | 0.230 to 0.439 | 504/900 |
| Resolve angle includes using the known system paths for this input | 0.262 | 0.125 to 0.309 | 494/900 |
| Inline tokenisation and trim ASCII whitespace around directive prefixes | 0.062 | 0.001 to 0.293 | 470/900 |
| Accept common declaration prefixes before searching for prototypes | −0.037 | −0.076 to 0.080 | 448/900 |
| Compare builtin macro names as bytes before checking their definitions | −0.039 | −0.083 to 0.039 | 449/900 |
| Reserve 1,024 macro table entries on the first definition | −0.144 | −0.517 to −0.002 | 417/900 |

The top four ranges overlap. The experiments estimate opportunities on
one fixed input and their savings cannot be added. In particular, the
embedded headers and fixed paths assume an unchanging installation, the
direct write lacks atomic replacement and the main thread lacks the
compiler worker's large stack. None of these shortcuts ships in kqcc.

For step 52, start by measuring how much of the header read cost comes
from repeated file operations. In this stdio build, 31 reads covered 25
distinct paths. Keep checking include order and file identity. Measure
ordinary token handling separately, since the scanning trial changed
only a small part of the work shared by all three inputs.

#### Step 52 header processing

The [step 51 profile](#step-51-profiles) pointed to header reads. In a
single-source build, [tape.rs](src/preprocess/tape.rs) now retains the
text of a header by resolved path for the translation unit. Header
search, include guards and `#pragma once` run before the lookup. A hit
gets a new scanner, file number, conditional stack and line mappings.
The compiler still records the original file's device and inode for
output protection. On stdio, `--stats` reported 25 header reads and six
hits, down from 31 reads.

For ordinary lines, [macros.rs](src/preprocess/macros.rs) uses a 256-byte
table indexed by identifier length and first byte. A missing bit rules
out a user-defined macro without hashing its spelling. Possible matches
still need a full lookup. Builtins have a separate check. Clearing a bit
on `#undef` could hide another name, so bits stay set until the end of
the translation unit.

An earlier trial used a queue to avoid reversing each line of tokens.
It took longer than text reuse alone on all four inputs in that trial,
so the compiler keeps the original vector.

**Measurements.** On CPU 4 of the [step 50 VM](#step-50-measurements),
compare release builds against `22eb435` with the same Rust 1.85.1
toolchain. Use [benchmark.py](tools/benchmark.py)'s `sample` and
`measure`, one warm-up, rotating order, fresh objects, one process
per file and no `--stats` or incremental cache. Use the usual stdio,
Lua and SQLite inputs and two single-source tests.

- Repeated includes alternate a defined and undefined `V` for 100 pairs
  of includes of one unguarded header. Its `#if V` selects between
  `int f(void);` and `int g(void);`.
- Ordinary declarations include a header with 6,000 prototypes of the
  form `int fn0(int value, void *data);` through `fn5999`, one per line.

The first comparison gives median milliseconds per build. The last column
combines text reuse and the macro check.

| Input | Rounds | Step 51 | Text reuse | Both |
|---|---:|---:|---:|---:|
| stdio | 300 | 7.364 | 6.923 | 7.040 |
| Repeated includes | 90 | 5.447 | 4.055 | 4.431 |
| Ordinary declarations | 90 | 15.383 | 15.610 | 13.862 |
| Lua | 12 | 672.517 | 663.665 | 656.188 |
| SQLite | 12 | 453.788 | 507.076 | 498.702 |

A second comparison alternated step 51 and the combined build. Each
cell gives the median and range in milliseconds.

| Input | Rounds | Step 51 | Step 52 |
|---|---:|---:|---:|
| stdio | 300 | 8.030 (3.009–38.867) | 7.623 (3.129–78.314) |
| Repeated includes | 90 | 6.115 (2.553–19.239) | 4.720 (1.692–16.642) |
| Ordinary declarations | 90 | 18.959 (10.611–61.695) | 19.152 (8.620–52.252) |
| Lua | 36 | 755.776 (518.646–1011.905) | 761.866 (490.262–1192.071) |
| SQLite | 36 | 460.707 (369.448–767.132) | 454.092 (365.554–746.350) |

Repeated includes took 19–23% less time across the two comparisons.
The stdio medians fell by 4–5%. The other three inputs changed direction
between runs. The shared VM's wide ranges make small differences uncertain.
To put more of the work in ordinary header lines, repeat the three-way
comparison with 60,000 prototypes. Over 90 rounds the medians were
195.188 ms, 183.107 ms and 172.648 ms respectively. The macro check
saved 5.7% relative to text reuse alone on that larger input.

For each change, compare `-E` output, diagnostics, exit status and
`-c` object bytes with step 51. The combined build and the text reuse
build matched on all 37 stdio, Lua and SQLite sources and 138
preprocessor cases from `tests/run` and `tests/errors`.

#### Step 53 benchmarks

On the [step 50 VM](#step-50-measurements), use the same Rust 1.85.1
release profile, headers, flags and compiler versions throughout.
Pin the [serial benchmark](tools/benchmark.py) to CPU 4, compile each
source in its own process with caching off and rotate the starting
compiler after each timed round. Both five-input runs report
median wall times and ranges in milliseconds over eight rounds after
one warm-up, without `--stats`.

**Starting point.** The first run included step 51 (`22eb435`), the
intermediate build with header text reuse, step 52 (`9a4c8fa`) and tcc.
Step 52 beat tcc on Return 42 only.

| Input | Step 51 | Text reuse | Step 52 | tcc |
|---|---:|---:|---:|---:|
| Return 42 | 2.032 (1.569–3.468) | 2.246 (1.450–3.157) | 1.807 (1.536–2.221) | 1.994 (1.418–5.530) |
| stdio | 5.628 (4.632–6.844) | 4.928 (4.575–5.342) | 5.143 (4.160–5.818) | 2.812 (2.532–3.410) |
| Generated 3,000 | 281.948 (250.629–371.075) | 303.647 (267.285–355.153) | 301.207 (261.749–337.435) | 262.564 (238.539–348.252) |
| Lua | 677.206 (565.561–825.243) | 625.344 (543.152–683.606) | 651.139 (534.408–761.868) | 285.864 (245.574–344.853) |
| SQLite | 413.222 (327.897–816.063) | 465.023 (349.552–769.849) | 564.123 (332.922–835.473) | 240.440 (134.315–426.163) |

**Choosing the changes.** Separate step 52 `--stats` runs put line scanning
and tokenisation first among the timed preprocessing tasks for stdio
(0.597 ms), Lua (123.759 ms) and SQLite (63.782 ms). The next largest
for stdio was directive processing at 0.389 ms. For Return 42, writing
the output took 0.229 ms against 0.029 ms for parsing. These are medians
of 60 rounds for the small inputs and eight for Lua and SQLite, summing
each stage over all sources before taking the median.

- [Line scanning](src/preprocess/tokens.rs) skips copying whole-line
  comments and ordinary lines inside block comments. Splices and
  trigraphs still use the full translation path. A block comment
  followed by code retains the code's source location.
- [Output writing](src/main.rs) still writes a temporary file in a
  private directory and renames it into place. A successful rename
  leaves an empty directory that can be removed without listing it.
  On failure the driver also removes the temporary file.

**Focused checks.** Compare all three builds with `benchmark.sample`
and `benchmark.measure`. Use 300 rounds each for Return 42 and stdio,
and 100 for a source that includes a comment-only header and returns
42. The header repeats 5,000 groups of a single-line block comment,
a line comment and an eight-line block comment. Each body line has
64 letters. Repeat separately with `--stats` for half as many rounds.

| Input | Build 52 | Scanner only | Build 53 | Stage | Stage 52 | Scanner only | Stage 53 |
|---|---:|---:|---:|---|---:|---:|---:|
| Return 42 | 1.884 | 1.839 | 1.841 | Output write | 0.424 | 0.406 | 0.385 |
| stdio | 5.692 | 5.833 | 5.632 | Scanning | 0.683 | 0.629 | 0.627 |
| Comment header | 6.029 | 5.636 | 5.460 | Scanning | 1.678 | 1.107 | 1.070 |

**All five inputs.** To compare the changes in the same rounds, add
the step 52 binary and a build with only the scanner change to the
compiler list in `tools/benchmark.py`. Use the [eight-round command](CONTRIBUTING.md#compilation-benchmarks)
with the [local tcc paths](#step-50-measurements). Step 53 includes both
changes. Ranges in parentheses give the minimum and maximum.

| Input | Step 52 | Scanner only | Step 53 |
|---|---:|---:|---:|
| Return 42 | 2.215 (1.291–3.372) | 3.312 (1.585–6.221) | 3.062 (1.868–8.543) |
| stdio | 4.324 (3.981–7.708) | 4.637 (3.996–6.279) | 4.509 (3.881–7.221) |
| Generated 3,000 | 315.751 (223.636–496.788) | 356.247 (265.760–751.801) | 325.778 (262.145–743.672) |
| Lua | 634.604 (601.988–816.610) | 687.141 (519.366–1238.081) | 801.825 (538.309–842.482) |
| SQLite | 514.196 (296.426–731.030) | 452.422 (318.179–873.331) | 506.319 (325.276–797.782) |

| Input | Step 53 | gcc -O0 | clang -O0 | tcc |
|---|---:|---:|---:|---:|
| Return 42 | 3.062 | 32.898 (19.321–40.174) | 53.965 (44.136–86.048) | 3.228 (1.517–7.484) |
| stdio | 4.509 | 23.763 (20.873–25.477) | 43.457 (40.951–63.248) | 3.817 (2.869–5.810) |
| Generated 3,000 | 325.778 | 34147.063 (27348.528–36659.134) | 9457.758 (7043.698–10588.759) | 360.083 (225.635–610.477) |
| Lua | 801.825 | 3616.156 (3245.416–4310.494) | 3894.648 (3276.313–4789.090) | 366.544 (251.780–498.460) |
| SQLite | 506.319 | 8767.425 (7654.010–10222.721) | 4009.870 (3317.327–4544.137) | 210.273 (160.837–296.139) |

Step 53 beat gcc and clang on all five inputs. It beat tcc on Return 42
by 0.166 ms and the generated program by 34.305 ms. That is two wins,
one short of the target. It trailed tcc by 0.692 ms on stdio, 435.281 ms
on Lua and 296.046 ms on SQLite. The scanner alone beat tcc only on the
generated input. Step 52 also had two wins in these rounds. The generated
input changed places with tcc between runs, so these results do not
establish a repeatable second win.

**Regressions and repeat runs.** Relative to step 52 in the same eight
rounds, step 53 took 38.2% longer on Return 42, 4.3% longer on stdio,
3.2% longer on the generated program and 26.4% longer on Lua. SQLite
took 1.5% less time. The 300-round comparison above showed small gains
on both short inputs. To check the other three, alternate just step 52
and step 53 for 24 rounds after one warm-up.

| Input | Step 52 (ms) | Step 53 (ms) | Rounds faster in step 53 |
|---|---:|---:|---:|
| Generated 3,000 | 324.080 (268.004–532.703) | 306.315 (252.946–423.280) | 15/24 |
| Lua | 620.250 (475.277–982.388) | 624.212 (494.830–1092.853) | 14/24 |
| SQLite | 354.896 (268.625–546.472) | 357.934 (252.467–460.634) | 11/24 |

Lua's median was 0.6% slower in this comparison. The wide ranges and
changes in direction leave the overall effect on build times uncertain.
In eight separate `--stats` rounds, median scanning time fell from
106.576 to 95.516 ms on Lua and from 73.483 to 68.388 ms on SQLite.
Parsing dominated the generated program at 248.611 and 248.598 ms.
It spent no measurable time scanning preprocessor lines.

All five program checks passed, including the Lua and SQLite comparisons.
The scanner build and the combined build matched step 52 on all 39
benchmark sources and 140 preprocessor test cases. The checks compared
`-E` output, `-c` object bytes, diagnostics and exit status. Another 120
generated cases with mixed comments, splices, trigraphs and line endings
gave the same `-E` results before and after both changes.

#### Step 54 cache profiles

Run the five [step 50 scenarios](#step-50-measurements) once with
[`--stats`](#profiling-kqcc) to locate work in a cache hit. Use fresh
release trees and a release compiler.

```sh
cargo build --release
tools/large_programs.py -j2 --profile-cache git-2.49.0 redis-7.2.7 busybox-1.37.0
```

[rebuilds.py](tools/rebuilds.py) sums the reports from one serial
`kqcc -c` invocation per source. It saves the populated cache, restores
a fresh copy before each warm build and checks every object against
a clean build of the same inputs. Use `--measure` separately to compare
uninstrumented wall times. These profiles include instrumentation,
exclude process startup and omit work outside the timers. The projects
ran concurrently on the [step 50 VM](#step-50-measurements), pinned
to CPUs 1, 2 and 3 respectively. Load varied between passes.

**Where the time goes.** Times are milliseconds summed over 406 Git,
137 Redis or 571 BusyBox files per build. The Redis totals include
44 sources in the four bundled libraries.

| Build | Preprocess | Parse | Generate code | Function cache | Emit object | Write object |
|---|---:|---:|---:|---:|---:|---:|
| Git clean | 16,974.045 | 3,994.949 | 173.537 | 0.000 | 166.349 | 172.652 |
| Git populate | 14,619.812 | 3,812.289 | 145.292 | 669.735 | 149.271 | 122.800 |
| Git unchanged | 19,718.663 | 4,903.351 | 0.000 | 350.799 | 176.281 | 182.946 |
| Git source edit | 19,309.323 | 4,793.136 | 0.041 | 363.437 | 189.673 | 508.843 |
| Git header edit | 15,982.054 | 4,293.177 | 9.634 | 1,441.937 | 148.381 | 206.958 |
| Redis clean | 4,081.993 | 1,029.133 | 28.310 | 0.000 | 44.969 | 49.994 |
| Redis populate | 3,640.720 | 1,027.013 | 27.858 | 244.647 | 44.069 | 41.104 |
| Redis unchanged | 4,486.533 | 1,287.877 | 0.000 | 71.870 | 45.316 | 94.212 |
| Redis source edit | 3,542.094 | 941.494 | 0.006 | 70.885 | 41.725 | 80.310 |
| Redis header edit | 3,554.683 | 965.370 | 0.088 | 90.622 | 43.533 | 60.860 |
| BusyBox clean | 28,914.529 | 4,310.304 | 45.208 | 0.000 | 174.926 | 530.599 |
| BusyBox populate | 32,400.708 | 5,332.655 | 56.736 | 1,195.208 | 196.083 | 431.636 |
| BusyBox unchanged | 27,239.862 | 4,160.617 | 0.000 | 264.513 | 176.535 | 437.527 |
| BusyBox source edit | 23,271.531 | 3,658.120 | 0.008 | 204.889 | 157.299 | 157.967 |
| BusyBox header edit | 24,637.204 | 3,801.454 | 5.392 | 899.641 | 158.795 | 105.620 |

**Cost of an unchanged build.** The next table gives more detail in
milliseconds. Header lookup through system declarations belong to
preprocessing. Header read includes the cache read and validation.
Function input validation belongs to parsing. The function cache
includes its read, decode, encode and write times. Encoding includes
checking for pending output even when nothing needs writing. The header
cache write timer likewise covers the final check for pending headers.

| Unchanged rebuild | Git | Redis | BusyBox |
|---|---:|---:|---:|
| Input read | 18.8 | 9.0 | 10.0 |
| Header lookup | 1,904.7 | 544.8 | 2,526.7 |
| Header read | 3,879.2 | 702.9 | 4,475.8 |
| Header cache read | 1,764.1 | 278.8 | 2,010.4 |
| Header validation | 302.2 | 49.4 | 349.0 |
| Line scanning and tokenisation | 3,292.5 | 708.5 | 4,406.1 |
| Directives | 3,398.9 | 658.2 | 6,612.4 |
| Macro expansion | 797.4 | 479.4 | 975.3 |
| System declarations | 2,651.7 | 476.5 | 2,954.2 |
| Function input validation | 316.2 | 63.9 | 145.9 |
| Function cache read | 158.0 | 37.4 | 179.4 |
| Function cache decode | 85.5 | 15.0 | 43.0 |
| Function cache encode | 3.5 | 2.2 | 6.4 |
| Function cache write | 0.0 | 0.0 | 0.0 |
| Header cache write | 4.6 | 2.5 | 5.7 |

Preprocessing and parsing accounted for 97.1% of the sum of top-level
stage times on Git, 96.3% on Redis and 97.2% on BusyBox. All 93,397
functions reused their machine code. The compiler still parsed 14,530
bodies, processed declarations and expanded macros to check the inputs.
Even a persistent header hit requires reading the header and checking
its contents. Git scanned 11.8 million tokens on the unchanged pass,
down from 45.2 million on the clean pass, but performed the same
14.3 million macro lookups. Skipping code generation alone leaves
most of this work in place.

**Why definitions are parsed again.** The first four count columns
partition the definitions at the body check. A stateful body can
introduce declarations or allocate static storage, so kqcc must parse it
again. A declaration miss means the preceding input or prefix length
differs. A body input miss means the prefix matched but the source or
expanded tokens differed. The last two columns partition the same
definitions by machine code reuse. A changed key means the resolved
function no longer matches the cached code.

| Build | Bodies skipped | Stateful | Declarations | Body input | Code reused | Key changed |
|---|---:|---:|---:|---:|---:|---:|
| Git unchanged | 56,181 | 10,820 | 0 | 0 | 67,001 | 0 |
| Git source edit | 56,178 | 10,820 | 3 | 0 | 67,000 | 1 |
| Git header edit | 14,210 | 10,820 | 41,565 | 406 | 66,189 | 812 |
| Redis unchanged | 6,173 | 1,784 | 0 | 0 | 7,957 | 0 |
| Redis source edit | 6,068 | 1,784 | 105 | 0 | 7,956 | 1 |
| Redis header edit | 6,005 | 1,784 | 164 | 4 | 7,950 | 7 |
| BusyBox unchanged | 16,513 | 1,926 | 0 | 0 | 18,439 | 0 |
| BusyBox source edit | 16,328 | 1,926 | 185 | 0 | 18,438 | 1 |
| BusyBox header edit | 15,947 | 1,926 | 0 | 566 | 17,873 | 566 |

On the populate pass all 93,397 body checks and code lookups missed
because there was no entry. Git, Redis and BusyBox had 227, 249 and
362 missing header entries respectively. Later sources could already
reuse entries from earlier ones. The unchanged passes had 89,312,
13,917 and 121,065 persistent header hits respectively. No warm pass
had missing or invalid headers, rejected snapshots, missing function
entries, invalid references or failed relocations.

The Git header edit changed all 406 objects. It also invalidated the
declaration prefix for 41,565 bodies, yet only 812 functions needed new
code. The Redis header edit changed four objects and seven code keys.
The BusyBox header edit changed 566 objects and 566 code keys.
An edit to a stateful body can change later declaration prefixes even
when those functions still produce the same code. A function hit also
leaves object construction, relocation records and output writes to do.

All five passes matched clean objects byte for byte, including both
edits. All three programs passed their checks against gcc, including
four Redis database reloads and the names of all 402 BusyBox applets.

#### Step 55 whole-file validation

Step 55 introduced [validation](src/preprocess/validation.rs) for C
sources compiled to objects, including multi-input links. It skipped
`-E`, direct single-source executables and prebuilt inputs. This first
version always compiled the object. Today, use `--verify-objects` with
`--incremental` to reproduce that comparison. By default a match
[restores the object](#step-56-object-restoration).

A successful compilation can produce a `.check` file. A hash of the
canonical source path locates it. The record contains the following
information, with lengths for variable-sized fields and a checksum.

- The format and compiler versions, and the same executable identity as
  the function cache (device, inode, change time with nanoseconds and size).
- The working directory, canonical and original source paths, exact
  source bytes, ordered include directories and ordered `-D` and `-U`
  actions. Output names, worker counts and linker arguments do not
  change an individual object.
- Each include request with its origin and search rules, including
  `#include_next`, failed `__has_include` probes and includes skipped by
  guards. Record the selected path and system header status. Since
  [step 57](#step-57-header-edits), the validator stores canonical
  header paths only for `#pragma once` checks.
- The exact contents used by the preprocessor for each distinct header
  path, followed by the object bytes and ordered warning messages.

Before preprocessing, kqcc checks the record and repeats the searches
with the same resolver used by the compiler. This catches a higher
priority file appearing even when the previous winner is unchanged.
Source and header timestamps play no part in the comparison. A missing,
damaged or stale record counts as a miss. An expansion of `__DATE__` or
`__TIME__` anywhere in the translation unit, including a macro expansion
in a header, makes it time-dependent. No new record is saved for it.

After compilation, a predicted match must agree byte for byte with the
fresh record. A disagreement counts as a mismatch. Writes wait until
all workers finish discovering inputs and use the same atomic replacement
and input checks as the function cache. In the step 55 measurements,
the `whole-object validation` timer included record writes. Current
builds [time writes separately](#profiling-kqcc).
Collecting dependencies while preprocessing counts under preprocessing.

Run the [step 54 profile command](#step-54-cache-profiles). For every
incremental invocation, [rebuilds.py](tools/rebuilds.py) requires exactly
one decision and rejects any mismatch. It checks the resulting object
and diagnostics against a clean build of the same inputs, including
after each edit. The [driver tests](tests/suite.rs) also cover same-size
edits with restored timestamps, disappearing inputs, changed macro
options, symlinks, compiler replacement and token-pasted clock macros.

On the [step 50 VM](#step-50-measurements), each project ran once on
its own CPU with one compiler process per source. The three runs
overlapped. The table shows verified matches out of the sources in each
project, with a fresh copy of the populated cache before each rebuild.
The last column counts objects whose bytes changed in the clean
shared-header build.

| Project | Sources | Unchanged | Source edit | Header edit | Changed objects |
|---|---:|---:|---:|---:|---:|
| Git | 406 | 406 | 405 | 0 | 406 |
| Redis | 137 | 137 | 136 | 78 | 4 |
| BusyBox | 571 | 571 | 570 | 5 | 566 |

All 1,114 files missed on population. Every unchanged file matched,
and each single-source edit caused one miss. No prediction disagreed
with a fresh compilation. All objects and diagnostics matched the clean
builds. All three linked programs passed their checks against gcc.
A header change can invalidate a record without changing object bytes.
For example, 59 Redis sources read the edited header, but only four
objects changed. This check is deliberately conservative.

Validation has a storage cost. Each record contains its own copy of
the headers, even when hundreds of sources read the same files.
The populated caches grew from approximately 151, 36 and 105 MB in
[step 54](#step-54-cache-profiles) to 708, 151 and 882 MB for Git,
Redis and BusyBox respectively. These profiles verify correctness.
They cannot establish rebuild speedups while every file still compiles.

#### Step 56 object restoration

A successful [input check](#step-55-whole-file-validation) now bypasses
the function cache, preprocessor, parser and object writer. The driver
uses the object in memory, even when linking several inputs. It replays
the recorded warnings in input order. Header validation collects device
and inode from the same open files it reads, so a hit still protects
headers against output and cache writes by any worker.

`--verify-objects` keeps the step 55 comparison available. Use this flag
with `--incremental` to investigate reuse decisions. `--stats` counts
verified and restored objects under `whole-object matches`. Only actual
restorations count under `objects restored`. Function and token counts
exclude work skipped by an object hit.

The [tests](tests/suite.rs) delete output files, truncate a record,
interrupt replacement with a file size limit and run workers in
parallel. A damaged record falls back to compilation. A failed write
leaves the previous record intact.


One instrumented pass per case on the [step 50 VM](#step-50-measurements).
Times in seconds sum serial compiler invocations, including startup.
Peak memory is the largest RSS in MiB for one invocation. Cache sizes
are decimal MB after population. Each cell for a build shows time / peak
memory. Projects ran concurrently on CPUs 1–3. Shared VM load varies,
so use these samples for diagnosis rather than speed targets.

| Project | Clean | Populate | Unchanged | Source edit | Header edit | Cache MB |
|---|---:|---:|---:|---:|---:|---:|
| Git | 28.372 / 9.39 | 31.973 / 14.84 | 4.781 / 4.75 | 4.670 / 12.67 | 24.280 / 17.46 | 707.7 |
| Redis | 6.006 / 10.43 | 5.745 / 14.48 | 1.726 / 5.43 | 1.451 / 15.25 | 4.571 / 15.24 | 151.3 |
| BusyBox | 33.524 / 24.91 | 36.534 / 28.99 | 6.382 / 4.38 | 12.704 / 15.18 | 45.216 / 30.15 | 881.4 |

All objects and diagnostics matched clean builds for the same inputs.

Unchanged builds restored 406 Git, 137 Redis and 571 BusyBox objects.
Each source edit recompiled exactly one file. Header edits recompiled
406, 59 and 566 files respectively. The 613 single-file test inputs
also matched step 54 on status, diagnostics and object bytes.

#### Step 57 header edits

[Step 54](#step-54-cache-profiles) showed that header lookup and reads
take a large part of preprocessing. After a whole-object miss, the
preprocessor now consumes header bytes already read for that source.
This includes the first changed header if its size stayed the same.
The driver retains the input file identity for write protection. Each
inclusion still evaluates directives in its own macro environment.

The include search still checks the exact selected path. The validator
records canonical paths only when the preprocessor uses one to mark or
test a `#pragma once` file. This removes a filesystem traversal for each
ordinary search. The [edit test](tests/run/pp_header_edits.c) changes
a macro, swaps two fields and edits an inline function. It compares
each incremental object to a clean one and runs the linked program.

For a focused test, include 120 headers defining X0 through X119 to 1
and return X119 from main. Alternate the last definition between 1 and
2, keeping its size fixed. After population, alternate the order of the
step 56 and 57 binaries on CPU 4 for 59 pairs of `-c` builds without
stats. The median fell from 6.344 ms (5.282–9.962) to 5.482 ms
(4.489–7.577). A separate stats pass counted 120 reads reused.
Every object matched a clean build.

One instrumented pass per case on the [step 50 VM](#step-50-measurements).
Times in seconds sum serial compiler invocations, including startup.
Peak memory is the largest RSS in MiB for one invocation. Cache sizes
are decimal MB after population. Each cell for a build shows time / peak
memory. Projects ran concurrently on CPUs 1–3. Shared VM load varies,
so use these samples for diagnosis rather than speed targets.

| Project | Clean | Populate | Unchanged | Source edit | Header edit | Cache MB |
|---|---:|---:|---:|---:|---:|---:|
| Git | 30.477 / 9.39 | 26.023 / 14.75 | 4.578 / 6.18 | 4.142 / 12.48 | 23.198 / 17.37 | 698.4 |
| Redis | 8.085 / 10.44 | 8.210 / 14.39 | 1.225 / 6.50 | 1.503 / 15.21 | 4.029 / 15.01 | 149.7 |
| BusyBox | 37.363 / 24.91 | 36.336 / 29.00 | 6.605 / 5.75 | 5.488 / 15.01 | 43.696 / 30.13 | 869.2 |

All objects and diagnostics matched clean builds for the same inputs.

| Header edit | Files recompiled | Objects changed | Reads reused | Check (ms) | Write (ms) |
|---|---:|---:|---:|---:|---:|
| Git | 406 | 406 | 157 | 1,288.221 | 396.575 |
| Redis | 59 | 4 | 160 | 271.996 | 139.800 |
| BusyBox | 566 | 566 | 3,430 | 2,908.171 | 2,276.785 |

The check column includes record reads, validation and preparation of
replacement records. The write column covers publishing the new object
records. It excludes the separate function cache. For BusyBox these
two stages still cost 5.185 seconds when 566 of 571 objects changed.
The checks avoid stale objects but remain conservative on Redis.

#### Step 58 speed goals

Repeat both [step 50 measurements](#step-50-measurements) twice on the
same shared VM with the step 57 release compiler (`1e9c30f`). Each run
has one warm-up and eight timed rounds, rotating the starting case and
restoring the original warm cache before each rebuild. The two runs
used the same configured source trees, flags and headers with separate
caches. As in step 50 the three projects and the serial comparison
overlapped on CPUs 1–4. Load varies. The times below exclude `--stats`.
The ranges in parentheses are the minimum and maximum.

**Serial compilation.** Median milliseconds. Count a win only when
kqcc beats tcc in both runs.

| Input | Run | kqcc | tcc | gcc -O0 | clang -O0 |
|---|---|---:|---:|---:|---:|
| Return 42 | A | 2.142 (1.768–2.704) | 1.990 (1.800–2.465) | 20.500 (18.889–28.506) | 41.705 (37.986–45.312) |
| Return 42 | B | 2.373 (1.440–14.877) | 2.143 (1.630–11.830) | 30.078 (19.073–61.165) | 71.366 (43.224–139.281) |
| stdio | A | 4.717 (4.333–4.979) | 3.451 (3.362–4.264) | 24.037 (23.218–24.882) | 44.936 (43.423–45.722) |
| stdio | B | 4.832 (4.520–6.448) | 3.489 (3.433–4.346) | 27.533 (24.373–92.379) | 50.511 (47.664–53.622) |
| Generated 3,000 | A | 370.366 (292.564–520.447) | 298.079 (273.742–897.824) | 35456.131 (29061.440–39917.303) | 10489.619 (8712.678–14790.294) |
| Generated 3,000 | B | 339.772 (320.506–1054.526) | 358.021 (290.362–931.440) | 36008.110 (31545.910–42215.942) | 11311.247 (9923.158–13558.823) |
| Lua | A | 548.655 (492.294–670.171) | 284.027 (251.371–425.183) | 3373.277 (2662.707–3754.696) | 3168.503 (2837.312–4176.139) |
| Lua | B | 813.548 (622.119–1107.127) | 295.622 (224.524–652.956) | 3984.917 (3601.250–5913.652) | 3724.632 (2771.615–7289.510) |
| SQLite | A | 449.125 (302.463–753.888) | 215.766 (161.157–303.580) | 10530.497 (7923.760–13964.315) | 4147.803 (3435.945–5074.815) |
| SQLite | B | 383.665 (314.155–1215.400) | 177.282 (159.910–288.032) | 10881.642 (8851.962–13765.447) | 4253.735 (3105.365–7245.483) |

kqcc beat gcc and clang on every input in both runs. It beat tcc
on the generated input in run B only. That gives zero of the three
required repeatable wins. The goal of retaining both Return 42 and
the generated input also remains open. All five output comparisons
passed, including Lua and SQLite.

**Rebuilds.** Median seconds. Peak RSS in MiB and cache size in decimal
MB come from a separate pass. The last column compares each median with
the clean median for that project in that run. Negative values mean the
rebuild took less time.

| Project | Run | Build | Median (range) | Peak RSS | Cache MB | Change |
|---|---|---|---:|---:|---:|---:|
| Git | A | clean | 24.436 (19.239–28.540) | 9.45 | 0.00 | +0.0% |
| Git | A | populate cache | 28.091 (23.270–33.509) | 14.75 | 698.39 | +15.0% |
| Git | A | unchanged | 4.886 (4.272–6.305) | 6.18 | 698.39 | -80.0% |
| Git | A | source edit | 4.929 (4.416–5.473) | 12.55 | 698.39 | -79.8% |
| Git | A | header edit | 26.414 (25.275–32.566) | 17.37 | 698.44 | +8.1% |
| Git | B | clean | 25.587 (22.926–29.828) | 9.39 | 0.00 | +0.0% |
| Git | B | populate cache | 29.841 (27.242–38.263) | 14.82 | 698.39 | +16.6% |
| Git | B | unchanged | 5.160 (3.790–6.953) | 6.23 | 698.39 | -79.8% |
| Git | B | source edit | 5.756 (4.380–10.211) | 12.48 | 698.39 | -77.5% |
| Git | B | header edit | 28.619 (24.221–34.470) | 17.37 | 698.44 | +11.8% |
| Redis | A | clean | 7.080 (4.593–8.975) | 10.38 | 0.00 | +0.0% |
| Redis | A | populate cache | 6.855 (5.796–11.003) | 14.36 | 149.68 | -3.2% |
| Redis | A | unchanged | 1.413 (0.963–2.531) | 6.37 | 149.68 | -80.0% |
| Redis | A | source edit | 1.338 (1.060–1.855) | 15.15 | 149.68 | -81.1% |
| Redis | A | header edit | 4.706 (4.185–6.893) | 15.32 | 149.68 | -33.5% |
| Redis | B | clean | 4.596 (4.260–7.054) | 10.44 | 0.00 | +0.0% |
| Redis | B | populate cache | 6.380 (5.311–7.279) | 14.36 | 149.68 | +38.8% |
| Redis | B | unchanged | 1.365 (1.119–2.548) | 6.50 | 149.68 | -70.3% |
| Redis | B | source edit | 1.311 (1.010–3.044) | 15.21 | 149.68 | -71.5% |
| Redis | B | header edit | 4.705 (3.657–6.527) | 14.94 | 149.68 | +2.4% |
| BusyBox | A | clean | 33.849 (29.193–37.104) | 24.91 | 0.00 | +0.0% |
| BusyBox | A | populate cache | 35.857 (32.558–42.642) | 28.92 | 869.19 | +5.9% |
| BusyBox | A | unchanged | 6.672 (5.713–8.534) | 5.75 | 869.19 | -80.3% |
| BusyBox | A | source edit | 6.890 (6.204–9.497) | 14.98 | 869.19 | -79.6% |
| BusyBox | A | header edit | 36.943 (34.126–44.520) | 30.13 | 870.30 | +9.1% |
| BusyBox | B | clean | 34.567 (30.259–42.320) | 24.91 | 0.00 | +0.0% |
| BusyBox | B | populate cache | 39.610 (35.082–48.377) | 28.91 | 869.19 | +14.6% |
| BusyBox | B | unchanged | 7.244 (6.381–9.537) | 5.75 | 869.19 | -79.0% |
| BusyBox | B | source edit | 7.867 (6.535–8.636) | 15.02 | 869.19 | -77.2% |
| BusyBox | B | header edit | 41.713 (31.349–50.693) | 30.20 | 870.30 | +20.7% |

A pass requires meeting the target in both runs.

| Project | Unchanged (−25%) | One source (−20%) | Shared header (≤ +5%) |
|---|---|---|---|
| Git | Pass | Pass | Miss |
| Redis | Pass | Pass | Pass |
| BusyBox | Pass | Pass | Miss |

Each project met both the unchanged and single-source goals. Redis
also met the header limit. Git and BusyBox missed it in both runs.
Every incremental object matched a clean build for the same inputs.
The three fresh application builds passed their checks against gcc,
including four Redis database reloads and all 402 BusyBox applet names.
Formatting, Clippy, 72 Rust tests and 12 benchmark tests passed.

#### Step 59 KQ Ripple

Use `--ripple --incremental cache -c file.c` for both builds of an
edit. Each input gets a sorted list of bodies parsed and functions
generated in this invocation. An empty list means no work at that
stage. Compare the output byte for byte with the last successful
traced output in the cache. A new or damaged trace starts a baseline.
A whole-object hit can report both empty lists without running the
preprocessor. Start with an empty directory to capture the initial
dependency graph too.

Ripple records the replacement tokens of macros whose expansions reach
the parser, declaration and body ranges, named record definitions and
identifier references. It follows references through aliases and other
declarations. The edges are candidates. Shadowing can add extra edges,
and conditionals, empty expansions and removed names may show up only
as changes to the resulting tokens. The compact fingerprints are for
reporting only. They never authorize a cache hit. The optional
`.ripple` file includes the previous output bytes. Warnings are kept
separate and the report follows input order even with multiple workers.

Run `tools/large_programs.py` with `--profile-cache` and again with
`--profile-ripple` on the same trees. The second pass checks the output
status against clean object bytes for every input and requires the Redis
macro to appear in the report. The following tables use the same edits
as [step 58](#step-58-speed-goals). The first has tracing off.

One instrumented pass per case on the [step 50 VM](#step-50-measurements).
Times in seconds sum serial compiler invocations, including startup.
Peak memory is the largest RSS in MiB for one invocation. Cache sizes
are decimal MB after population. Each cell for a build shows time / peak
memory. Projects ran concurrently on CPUs 1–3. Shared VM load varies,
so use these samples for diagnosis rather than speed targets.

| Project | Clean | Populate | Unchanged | Source edit | Header edit | Cache MB |
|---|---:|---:|---:|---:|---:|---:|
| Git | 52.919 / 9.59 | 62.716 / 14.88 | 4.407 / 6.31 | 4.619 / 12.61 | 28.753 / 17.43 | 698.4 |
| Redis | 16.098 / 10.50 | 16.594 / 14.47 | 1.656 / 6.55 | 1.504 / 14.96 | 13.191 / 15.07 | 149.7 |
| BusyBox | 69.875 / 24.97 | 62.702 / 29.03 | 7.362 / 5.81 | 6.650 / 15.14 | 45.402 / 30.26 | 869.2 |

All objects and diagnostics matched clean builds for the same inputs.

With tracing on for the four incremental cases.

One instrumented pass per case on the [step 50 VM](#step-50-measurements).
Times in seconds sum serial compiler invocations, including startup.
Peak memory is the largest RSS in MiB for one invocation. Cache sizes
are decimal MB after population. Each cell for a build shows time / peak
memory. Projects ran concurrently on CPUs 1–3. Shared VM load varies,
so use these samples for diagnosis rather than speed targets.

| Project | Clean | Populate | Unchanged | Source edit | Header edit | Cache MB |
|---|---:|---:|---:|---:|---:|---:|
| Git | 27.759 / 9.52 | 65.179 / 27.72 | 5.488 / 6.31 | 5.492 / 20.66 | 58.766 / 31.09 | 764.1 |
| Redis | 10.603 / 10.49 | 23.343 / 31.21 | 3.472 / 6.50 | 1.796 / 31.69 | 10.141 / 32.85 | 167.5 |
| BusyBox | 33.483 / 24.97 | 65.111 / 39.73 | 7.674 / 5.77 | 7.968 / 25.45 | 64.370 / 40.71 | 925.9 |

All objects and diagnostics matched clean builds for the same inputs.

| Project | Edit | Parsed | Generated | Changed objects |
|---|---|---:|---:|---:|
| Git | source edit | 32 | 1 | 1 |
| Git | header edit | 52791 | 812 | 406 |
| Redis | source edit | 190 | 1 | 1 |
| Redis | header edit | 1454 | 7 | 4 |
| BusyBox | source edit | 285 | 1 | 1 |
| BusyBox | header edit | 2492 | 566 | 566 |

The Redis header edit traced `PROTO_REPLY_CHUNK_BYTES` in 4 translation
units. A string edit can change the data section even when the code
generator reuses instructions. Whole-object hits skip both stages.

Observed change in elapsed time with tracing on, in seconds. These
single passes include scheduling noise and a separate clean run.

| Project | Populate | Unchanged | Source edit | Header edit |
|---|---:|---:|---:|---:|
| Git | +2.463 | +1.081 | +0.873 | +30.013 |
| Redis | +6.749 | +1.816 | +0.292 | -3.050 |
| BusyBox | +2.409 | +0.312 | +1.318 | +18.968 |

For a paired check on CPU 2, alternate which mode runs first. After
one warm-up, take the median of nine invocations per mode, without
`--stats`. Keep a separate warm cache for each mode and compare the
objects to the configured build. The first pair restores the object.
The second pair uses `--verify-objects` to exercise the parser and the
function cache. Times are milliseconds.

| Input | Restore, trace off | Restore, trace on | Verify, trace off | Verify, trace on |
|---|---:|---:|---:|---:|
| Git git.c | 10.47 | 10.63 | 59.34 | 147.73 |
| Redis server.c | 13.46 | 14.32 | 88.50 | 209.86 |
| BusyBox ash | 11.44 | 13.73 | 78.66 | 157.81 |

Recording all expanded tokens and building the dependency graph
roughly doubled the cost of verification. Keep tracing opt-in.

#### Step 60 KQ Capsule

The function cache now stores the names of called functions and
relocation targets alongside machine code and the body. The parser
resolves those names in the current translation unit before it skips
the body. A new tentative object or prototype can change the numeric
IDs. The old IDs have no authority over a new translation unit.

Use Ripple's file-scope declaration boundaries even when the optional
report is off. Accept one inserted declaration of an independent
`int` or `long` object, typedef or no-argument prototype. Compare the
remaining history exactly and rule out the inserted name anywhere in
the saved declarations and in the candidate body. This conservative
test can reject a substring or a shadowed name. Such an insertion
cannot change the offsets of previously allocated static data.
Check the full body as raw source or expanded tokens, including
token boundaries. Count this path under `capsules reused` in `--stats`.

A changed layout, parameter type or other unproved edit falls back
to parsing. Machine code then requires an exact match of the resolved
tree and ABI key, with relocations bound through the current tree.
Bodies that allocate static data or introduce persistent declarations
still need parsing. Tests exercise ID shifts, a new field before an
accessed member, integer versus floating-point arguments, shadowing
and edits to a previously reused body.

For a focused check, generate a tentative `int value`, a function
`int add(int n) {return n+value;}` and 3,000 functions returning
`add(x + i)`, with a different integer literal for each i. Insert
`int extra;` at the beginning. On CPU 2 alternate steps 59 and 60
for one warm-up and nine timed invocations of `-c --incremental`,
restoring each compiler's warm cache each time. Check the object
against a fresh compile. Use a separate `--stats` pass for counts.

| Compiler | Median ms | Range ms | Bodies skipped | Functions reused |
|---|---:|---:|---:|---:|
| Step 59 | 67.40 | 46.33–138.66 | 0 | 3,001 |
| Step 60 | 40.11 | 15.31–77.79 | 3,001 | 3,001 |

The ranges overlap. The body counts give the clearest evidence of
work saved. The [step 58](#step-58-speed-goals) project edits below
change bodies and macros and did not trigger this insertion path.

One instrumented pass per case on the [step 50 VM](#step-50-measurements).
Times in seconds sum serial compiler invocations, including startup.
Peak memory is the largest RSS in MiB for one invocation. Cache sizes
are decimal MB after population. Each cell for a build shows time / peak
memory. Projects ran concurrently on CPUs 1–3. Shared VM load varies,
so use these samples for diagnosis rather than speed targets.

| Project | Clean | Populate | Unchanged | Source edit | Header edit | Cache MB |
|---|---:|---:|---:|---:|---:|---:|
| Git | 48.647 / 9.40 | 36.433 / 14.84 | 5.204 / 6.31 | 4.359 / 12.73 | 32.672 / 17.55 | 700.8 |
| Redis | 12.097 / 10.46 | 14.622 / 14.57 | 3.523 / 6.44 | 3.239 / 15.40 | 8.828 / 15.47 | 150.0 |
| BusyBox | 68.882 / 25.00 | 39.843 / 29.08 | 5.532 / 5.74 | 6.725 / 15.16 | 42.116 / 30.25 | 869.9 |

All objects and diagnostics matched clean builds for the same inputs.

#### Step 61 KQ Replay

In a multi-input compilation, a shared user header can now carry a
record of its first inclusion. The record belongs to the in-memory
[Header Tape](#shared-header-scanning) entry for that resolved path.
Keep the first version narrow. A header fits on one 4,096-byte tape
page and contains one or more simple typedefs, optionally mixed with
numeric object-like macro definitions. Use one declaration or directive
per logical line. Supported base types are `char`, `int`, `long`, `float`
and `double`. Only these built-in type IDs are copied across parsers.

Capture the actual macro replacements and the types registered by the
first parser. Check them against the scanned page. On another inclusion,
perform the usual include search, guard and depth checks. Verify that
none of the relevant names is already a macro before installing any
definitions. Preserve the tokens with fresh file numbers and offsets.
A file-scope declaration with a new name can apply its saved type
directly. A name already in scope or an include inside a function
goes through normal parsing. Nested includes, conditionals, warning
directives and system headers keep their normal processing. A new
invocation starts with a new in-memory tape. The disk cache still
validates header contents and include resolutions.

Use `--stats` to see headers and typedefs replayed, plus recording
and validation time. Force one worker with `-j1` for repeatable counts.
With parallel workers an inclusion that arrives before the record is
ready can simply run the normal path.

**Focused comparison.** Compile 48 files in one `-j1 -c` invocation.
Each includes the same 3,430-byte header containing `#define CONSTANT 42`
and 160 lines of the form `typedef int Value0;`, numbered from 0 to 159.
File i defines `Valuei fi(void) {return CONSTANT;}` with i replaced by
the file number. Alternate steps 60 and 61 on CPU 2 for one warm-up
and 21 timed rounds without stats. Compare all 48 objects byte for
byte after each run. Use a separate stats pass for validation and RSS.

| Project runs | Step 60 ms (range) | Step 61 ms (range) | Record ms | Validate ms | RSS KiB, before / after |
|---|---:|---:|---:|---:|---:|
| Concurrent | 80.74 (36.07–223.86) | 73.17 (37.58–245.97) | 0.064 | 0.914 | 2,472 / 2,568 |
| Finished | 35.88 (26.08–207.71) | 32.40 (22.17–78.61) | 0.083 | 2.412 | 2,472 / 2,564 |

The first run overlapped the project profiles. Repeat after they
finish to show the effect of load. All objects matched. Both runs
replayed 47 inclusions and 7,520 typedefs. The medians fell by
7.57 ms and 3.47 ms including validation. The validation timer
covers preprocessor checks. Name checks are part of parsing. The
ranges overlap, so the magnitude of the speedup is uncertain.

The [step 58](#step-58-speed-goals) project workloads use one process
per source file, so these runs measure the cost when no shared header
is available to replay.

One instrumented pass per case on the [step 50 VM](#step-50-measurements).
Times in seconds sum serial compiler invocations, including startup.
Peak memory is the largest RSS in MiB for one invocation. Cache sizes
are decimal MB after population. Each cell for a build shows time / peak
memory. Projects ran concurrently on CPUs 1–3. Shared VM load varies,
so use these samples for diagnosis rather than speed targets.

| Project | Clean | Populate | Unchanged | Source edit | Header edit | Cache MB |
|---|---:|---:|---:|---:|---:|---:|
| Git | 54.342 / 9.48 | 38.347 / 15.01 | 6.047 / 6.38 | 5.332 / 12.73 | 44.674 / 16.90 | 700.8 |
| Redis | 14.273 / 10.59 | 20.797 / 14.61 | 2.956 / 6.50 | 2.395 / 15.50 | 8.964 / 15.54 | 150.0 |
| BusyBox | 72.485 / 25.00 | 43.331 / 29.12 | 6.653 / 5.88 | 10.775 / 15.23 | 42.508 / 30.34 | 869.9 |

All objects and diagnostics matched clean builds for the same inputs.

#### Step 62 reproducible baselines

Use the [step 50 procedure](#step-50-measurements) on commit `850e118`.
This shared AMD EPYC 9V74 VM ran Linux 6.18.64, Python 3.12.14,
rustc 1.85.1, gcc 14.2.0, clang 19.1.7 and tcc 0.9.27. Run the
following sequence twice on logical CPU 4. Each case has one warm-up
and eight timed rounds with rotating order. Do not run projects or
serial benchmarks concurrently.

```sh
cargo build --release --locked
taskset -c 4 tools/benchmark.py --runs 8 \
    --lua-src lua-5.4.8/src --sqlite-src sqlite-amalgamation-3500400
taskset -c 4 tools/large_programs.py -j2 --measure git-2.49.0 redis-7.2.7 busybox-1.37.0
```

As in step 50, point tcc at its locally installed headers and runtime.
For the project rows we reused the configured copies and compiler
arguments from the large-program harness, calling its
[measurement function](tools/rebuilds.py) directly. Each run starts
with fresh caches. Clean objects are checked against the configured
build and each edit gets its own clean reference. The projects use
406, 137 and 571 serial compiler invocations per build respectively.

Median milliseconds with minimum and maximum in parentheses.

| Input | Run | kqcc | tcc | gcc -O0 | clang -O0 |
|---|---|---:|---:|---:|---:|
| Return 42 | A | 2.345 (1.496–35.167) | 2.659 (1.943–34.717) | 33.665 (18.676–83.503) | 66.548 (43.675–142.960) |
| Return 42 | B | 2.901 (1.770–33.480) | 2.219 (1.471–4.381) | 31.109 (19.445–49.967) | 58.405 (47.701–221.894) |
| stdio | A | 7.178 (4.545–8.577) | 4.865 (3.296–11.604) | 35.793 (27.007–56.049) | 54.979 (49.323–225.581) |
| stdio | B | 6.145 (4.304–14.804) | 4.318 (3.121–6.561) | 39.215 (29.697–53.923) | 75.869 (50.582–100.380) |
| Generated 3,000 | A | 371.210 (300.800–589.057) | 314.619 (280.138–471.473) | 33768.238 (30950.081–36710.316) | 8995.732 (8253.766–9535.220) |
| Generated 3,000 | B | 415.828 (282.511–699.773) | 315.171 (209.978–422.794) | 33389.130 (31671.071–37687.840) | 8870.937 (8197.549–11115.793) |
| Lua | A | 692.719 (530.389–992.235) | 337.209 (250.675–478.181) | 3768.886 (3213.027–4295.116) | 3461.449 (3143.261–3679.885) |
| Lua | B | 680.521 (546.972–843.563) | 343.519 (259.570–493.781) | 3732.793 (3361.803–4267.852) | 3965.707 (3125.153–5413.502) |
| SQLite | A | 460.910 (298.712–670.849) | 188.246 (120.804–482.169) | 9237.146 (8570.846–10990.899) | 3541.732 (2925.107–4960.851) |
| SQLite | B | 479.592 (390.226–629.985) | 200.126 (169.246–302.521) | 8773.184 (8225.306–10432.362) | 4130.310 (3443.172–4908.036) |

All five output checks passed twice. As in step 58, kqcc beat gcc
and clang in both runs on every input. The one tcc win was Return 42
in run A. Step 58 had one win on the generated program in run B.
Neither comparison produced a repeatable win.

Median seconds with minimum and maximum in parentheses. The change
is relative to the clean median in the same run. Peak RSS (MiB per
process), cache size (decimal MB) and functions reused come from a
separate stats pass. Whole-object hits skip function lookups.

| Project | Run | Build | Median (range) | Change | Peak RSS | Cache MB | Reused functions |
|---|---|---|---:|---:|---:|---:|---:|
| Git | A | clean | 24.983 (23.468–31.871) | +0.0% | 9.46 | 0.00 | 0 |
| Git | A | populate cache | 30.774 (27.607–34.093) | +23.2% | 14.95 | 700.83 | 0 |
| Git | A | unchanged | 5.235 (4.746–6.173) | -79.0% | 6.33 | 700.83 | 0 |
| Git | A | source edit | 5.678 (4.390–6.516) | -77.3% | 12.80 | 700.83 | 243 |
| Git | A | header edit | 32.784 (30.475–34.635) | +31.2% | 16.84 | 700.88 | 66,189 |
| Git | B | clean | 26.949 (23.501–28.216) | +0.0% | 9.46 | 0.00 | 0 |
| Git | B | populate cache | 31.457 (27.045–37.426) | +16.7% | 15.01 | 700.83 | 0 |
| Git | B | unchanged | 5.470 (4.933–7.179) | -79.7% | 6.25 | 700.83 | 0 |
| Git | B | source edit | 6.020 (5.097–7.749) | -77.7% | 12.80 | 700.83 | 243 |
| Git | B | header edit | 32.146 (29.264–34.966) | +19.3% | 16.90 | 700.88 | 66,189 |
| Redis | A | clean | 6.538 (6.014–7.457) | +0.0% | 10.49 | 0.00 | 0 |
| Redis | A | populate cache | 7.772 (6.413–8.740) | +18.9% | 14.61 | 149.98 | 0 |
| Redis | A | unchanged | 1.478 (1.112–2.013) | -77.4% | 6.50 | 149.98 | 0 |
| Redis | A | source edit | 1.754 (1.327–2.294) | -73.2% | 15.48 | 149.98 | 260 |
| Redis | A | header edit | 6.124 (4.675–6.568) | -6.3% | 15.54 | 149.98 | 6,027 |
| Redis | B | clean | 6.446 (5.035–7.072) | +0.0% | 10.52 | 0.00 | 0 |
| Redis | B | populate cache | 7.901 (6.744–9.166) | +22.6% | 14.67 | 149.98 | 0 |
| Redis | B | unchanged | 1.743 (1.463–2.111) | -73.0% | 6.69 | 149.98 | 0 |
| Redis | B | source edit | 1.804 (1.279–2.117) | -72.0% | 15.42 | 149.98 | 260 |
| Redis | B | header edit | 6.640 (5.295–7.169) | +3.0% | 15.67 | 149.98 | 6,027 |
| BusyBox | A | clean | 36.957 (34.355–40.881) | +0.0% | 25.07 | 0.00 | 0 |
| BusyBox | A | populate cache | 44.098 (41.308–49.726) | +19.3% | 29.11 | 869.88 | 0 |
| BusyBox | A | unchanged | 7.267 (5.125–7.635) | -80.3% | 5.83 | 869.88 | 0 |
| BusyBox | A | source edit | 7.846 (6.407–8.693) | -78.8% | 15.23 | 869.88 | 325 |
| BusyBox | A | header edit | 46.670 (43.700–51.281) | +26.3% | 30.38 | 871.34 | 17,872 |
| BusyBox | B | clean | 37.312 (33.729–41.364) | +0.0% | 25.00 | 0.00 | 0 |
| BusyBox | B | populate cache | 42.709 (39.363–45.731) | +14.5% | 29.11 | 869.88 | 0 |
| BusyBox | B | unchanged | 7.834 (7.481–9.055) | -79.0% | 5.88 | 869.88 | 0 |
| BusyBox | B | source edit | 8.174 (7.328–9.642) | -78.1% | 15.23 | 869.88 | 325 |
| BusyBox | B | header edit | 43.432 (38.182–47.303) | +16.4% | 30.34 | 871.34 | 17,872 |

Every object matched the reference for its inputs. Unchanged builds
and single-source edits beat the 25% and 20% savings targets in both
runs on all three projects. As in step 58, only Redis met the 5%
shared-header limit twice. Git's overhead was 31.2% and 19.3% versus
8.1% and 11.8% in step 58. BusyBox measured 26.3% and 16.4% versus
9.1% and 20.7%. The scheduling and compiler changed between steps.
These runs establish a baseline without isolating either effect.

#### Step 63 shared header contents

Walk the populated step 62 `.check` records and group header payloads
by exact byte equality, ignoring their paths. Count every copy after
the first as a duplicate. The cache columns include all files, measured
by length in decimal MB. The duplicate columns include only raw text.

| Project | Duplicate MB | Duplicates ≥ 4 KiB (MB) | Cache before (MB) | Cache after (MB) |
|---|---:|---:|---:|---:|
| Git | 487.5 | 378.1 | 700.8 | 322.9 |
| Redis | 96.2 | 80.9 | 150.0 | 69.2 |
| BusyBox | 710.5 | 559.8 | 869.9 | 310.4 |

Each large header uses a shared `.blob` file. A checksum selects the
file, a generation identifies the copy and a byte comparison checks
the current input. A missing, replaced or damaged copy causes a miss.
Concurrent writers can cause an extra miss. Keep smaller headers in
the validation record to avoid extra file opens.

The following times in seconds are single `--stats` passes with the
[profile harness](tools/rebuilds.py), one CPU per project with the
three projects running concurrently. The earlier step 61 compiler
has the same code as step 62. These numbers include instrumentation
and variable VM load. Use step 67 for repeated, isolated timings.

| Project | Compiler | Clean | Populate | Unchanged | Source edit | Header edit |
|---|---|---:|---:|---:|---:|---:|
| Git | Before | 54.342 | 38.347 | 6.047 | 5.332 | 44.674 |
| Git | After | 31.174 | 41.214 | 5.086 | 5.209 | 39.356 |
| Redis | Before | 14.273 | 20.797 | 2.956 | 2.395 | 8.964 |
| Redis | After | 7.280 | 9.090 | 2.653 | 1.587 | 8.592 |
| BusyBox | Before | 72.485 | 43.331 | 6.653 | 10.775 | 42.508 |
| BusyBox | After | 53.331 | 47.143 | 8.132 | 8.823 | 49.640 |

Objects and diagnostics matched the clean references in all cases.

#### Step 64 multiple declaration edits

Function snapshots save the parser's file-scope declaration boundaries
for both source text and expanded tokens. Compare the old and new ranges
in order. Skip up to 32 individual additions or removals of the simple
[step 60 forms](#step-60-kq-capsule). Replacing a declaration counts
as two changes. A different signature, record layout, initialiser or
ambiguous ordering stops the comparison. A spelling match in retained
declarations or the candidate body also prevents reuse. This deliberately
includes some unrelated matches, such as a name inside a longer word.

Run `cargo test capsules`. In [the edit fixture](tests/run/capsule_edits.c),
changing declarations before and between functions in either direction
skipped all three bodies. Adding a name shadowed by a local skipped two,
changing the width of `total` skipped one and changing `struct Record`
skipped none. Each check compares object bytes and diagnostics with a
clean compilation. The linked programs returned 42 after rebinding.

#### Step 65 guarded and nested headers

KQ Replay recognises a matching `#ifndef`, empty or numeric `#define`
and final `#endif` around an eligible single-page header. Restore the
guard only if its name and all required macro names are absent. Normal
scope and redeclaration checks still apply to the emitted typedefs.

If the first directive inside the guard is an include, restore only
the opening guard and resume at that directive. Expand its argument,
resolve its path and check guard, depth and once state as usual. Each
child can replay independently. The `headers replayed` counter includes
such partial replays. Warnings in the remaining input are processed
in the current translation unit.

Run `cargo test replay`. With one worker a second inclusion of
[the nested fixture](tests/run/pp_replay_nested.c) across translation
units replayed both headers. The tests vary include order, redefine
and undefine guards, select different children with a macro, and compare
objects, warnings and errors including locations with separate compiles.
Two workers may finish in either order, so only the serial tests require
a particular hit count.

#### Step 66 parsing after header edits

The Git edit changes two bodies in `abspath.c` according to
[`--ripple`](#step-59-kq-ripple). Adding a line to
`is_xplatform_dir_sep` also changes the assertion line number in
`regexec_buf`. Its string literals used to put the entire body in the
declaration history. The edit forced parsing of 42 of 77 functions
in this file. Now it requires three. Only two need new machine code.

For bodies whose only change to storage is appending literal bytes,
save those bytes and the original data offset. Restore them after
validating the function input and references. When a body changes,
reparse it and compare its literal record before skipping later bodies.
Static locals, pointer initialisers, alignment changes and declarations
with effects outside the function still take the conservative path.
Run `cargo test literal_replay` to check line shifts, `__func__` and
literal replacements of equal and different lengths.

One `--profile-cache` pass per compiler on the step 62 trees with the
projects running concurrently on CPUs 1–3. The times below sum
`function input validation` from `--stats` across the header edit.
They include checking the token stream and rebinding references. A
restored whole object contributes no function work. The separate
`--profile-ripple` pass checks the parsed and generated sets.

| Project | Step | Bodies skipped | Reparsed | Declaration misses | Validation (ms) |
|---|---:|---:|---:|---:|---:|
| Git | 63 | 14,210 | 52,791 | 41,565 | 311.007 |
| Git | 66 | 65,547 | 1,454 | 0 | 456.045 |
| Redis | 63 | 4,580 | 1,454 | 164 | 56.581 |
| Redis | 66 | 5,905 | 129 | 69 | 143.834 |
| BusyBox | 63 | 15,946 | 2,492 | 0 | 204.308 |
| BusyBox | 66 | 17,688 | 750 | 0 | 240.362 |

Ripple reported the following counts (parsed / generated / changed
objects) after the shared-header edits.

- Git 1,454 / 812 / 406
- Redis 129 / 7 / 4
- BusyBox 750 / 566 / 566

All objects and diagnostics matched clean builds for the same edits.

#### Step 67 incremental verification

Repeat the [step 62 project procedure](#step-62-reproducible-baselines)
on `3229ac9` with the same trees and release toolchain. Each run uses
a fresh cache, one warm-up and eight rotating timed rounds per project,
one project at a time on CPU 4. The harness now compares diagnostics
as well as object bytes outside the timed interval, including every
warm-up, timed round and stats pass. All comparisons passed.

Median seconds with minimum and maximum in parentheses. The change
is relative to the clean median in the same run. Peak RSS (MiB per
process), cache size (decimal MB) and functions reused come from a
separate stats pass. Whole-object hits skip function lookups.

| Project | Run | Build | Median (range) | Change | Peak RSS | Cache MB | Reused functions |
|---|---|---|---:|---:|---:|---:|---:|
| Git | A | clean | 26.635 (24.214–28.684) | +0.0% | 9.46 | 0.00 | 0 |
| Git | A | populate cache | 30.576 (29.118–32.771) | +14.8% | 13.80 | 334.63 | 0 |
| Git | A | unchanged | 5.508 (4.851–6.360) | -79.3% | 5.12 | 334.63 | 0 |
| Git | A | source edit | 5.658 (5.167–5.891) | -78.8% | 11.24 | 334.63 | 243 |
| Git | A | header edit | 29.152 (27.021–31.297) | +9.4% | 14.20 | 367.30 | 66,189 |
| Git | B | clean | 25.629 (22.925–27.500) | +0.0% | 9.48 | 0.00 | 0 |
| Git | B | populate cache | 29.665 (27.980–31.740) | +15.7% | 13.71 | 334.63 | 0 |
| Git | B | unchanged | 5.457 (4.710–10.802) | -78.7% | 5.05 | 334.63 | 0 |
| Git | B | source edit | 5.440 (4.763–7.013) | -78.8% | 11.30 | 334.63 | 243 |
| Git | B | header edit | 28.358 (26.087–30.037) | +10.6% | 14.19 | 367.30 | 66,189 |
| Redis | A | clean | 5.470 (4.846–5.897) | +0.0% | 10.57 | 0.00 | 0 |
| Redis | A | populate cache | 6.948 (6.690–7.516) | +27.0% | 13.69 | 72.63 | 0 |
| Redis | A | unchanged | 1.389 (1.039–1.767) | -74.6% | 5.62 | 72.63 | 0 |
| Redis | A | source edit | 1.568 (1.316–1.742) | -71.3% | 14.68 | 72.63 | 260 |
| Redis | A | header edit | 5.598 (4.368–6.151) | +2.3% | 13.95 | 73.66 | 6,027 |
| Redis | B | clean | 6.384 (5.040–6.874) | +0.0% | 10.58 | 0.00 | 0 |
| Redis | B | populate cache | 6.970 (6.439–8.694) | +9.2% | 13.63 | 72.63 | 0 |
| Redis | B | unchanged | 1.429 (0.896–3.111) | -77.6% | 5.56 | 72.63 | 0 |
| Redis | B | source edit | 1.581 (1.161–3.296) | -75.2% | 14.81 | 72.63 | 260 |
| Redis | B | header edit | 5.117 (4.505–8.221) | -19.8% | 13.86 | 73.66 | 6,027 |
| BusyBox | A | clean | 34.365 (32.948–41.070) | +0.0% | 25.07 | 0.00 | 0 |
| BusyBox | A | populate cache | 41.428 (39.525–44.810) | +20.6% | 28.20 | 320.65 | 0 |
| BusyBox | A | unchanged | 7.136 (6.617–8.403) | -79.2% | 4.69 | 320.65 | 0 |
| BusyBox | A | source edit | 7.514 (6.651–9.464) | -78.1% | 14.55 | 320.99 | 325 |
| BusyBox | A | header edit | 42.641 (37.749–45.077) | +24.1% | 28.60 | 323.00 | 17,872 |
| BusyBox | B | clean | 36.297 (32.691–37.697) | +0.0% | 25.07 | 0.00 | 0 |
| BusyBox | B | populate cache | 41.690 (39.388–43.007) | +14.9% | 28.27 | 320.65 | 0 |
| BusyBox | B | unchanged | 7.489 (6.093–8.806) | -79.4% | 4.82 | 320.65 | 0 |
| BusyBox | B | source edit | 7.797 (6.944–8.809) | -78.5% | 14.49 | 320.99 | 325 |
| BusyBox | B | header edit | 42.593 (39.176–43.997) | +17.3% | 28.64 | 323.00 | 17,872 |

Each pair below gives run A / run B. Unchanged and single-source goals
require savings of at least 25% and 20% respectively. The header limit
allows up to 5% extra time. All three projects passed the first two
checks in both runs. Only Redis passed the third twice.

| Project | Unchanged | Single source | Shared header |
|---|---|---|---|
| Git | pass / pass | pass / pass | miss / miss |
| Redis | pass / pass | pass / pass | pass / pass |
| BusyBox | pass / pass | pass / pass | miss / miss |

Compared with step 62, Git's header rebuild improved from 32.784 and
32.146 seconds to 29.152 and 28.358 seconds. BusyBox improved from
46.670 and 43.432 to 42.641 and 42.593 seconds. The
[reduction in parsing](#step-66-parsing-after-header-edits) left the
cost of preprocessing affected files and validating and updating caches.

#### Step 68 startup and output replacement

A single input can use the main thread if its Linux stack soft limit
already permits 256 MiB or can be raised to that value within the hard
limit. Otherwise use a worker with its own stack. Multi-input builds
keep their job limit. Record the device and inode of each opened file.
For output, write an unnamed sibling file, link the finished file to a
spare name, close it and rename it over the destination. Fall back to
the private directory on systems without unnamed-file support. Both
paths honour the umask and check input identities before writing.

Compare `f9b634f` and this step with caching off on CPU 4. Use one
warm-up and 150 alternating pairs of fresh processes. Time `--version`
or `kqcc tests/run/NAME.c -o OUTPUT` with and without a previous
output. Check executable bytes and exit status outside the timer.
These are wall medians in milliseconds on a shared VM.

| Operation | Before | After |
|---|---:|---:|
| Version query | 1.909 | 1.994 |
| Return 42, fresh | 2.973 | 2.392 |
| Return 42, replacement | 2.870 | 2.671 |
| stdio, fresh | 8.724 | 8.506 |
| stdio, replacement | 8.711 | 8.201 |

In 75 separate replacement pairs with `--stats`, median input read
time rose from 0.009 to 0.017 ms on Return 42 and 0.010 to 0.019 ms
on stdio. This now includes identity tracking. Median output write
time fell from 0.314 to 0.308 ms and 0.285 to 0.257 ms respectively.
`strace -f` confirmed one source metadata query, no worker creation
and no directory creation or removal on the fast path. Small timing
differences can be obscured by process scheduling.

#### Step 69 system header processing

Use [the stdio profiler](tools/profile_stdio.py) with the step 62 Lua
and SQLite paths. The initial eight-round profiles on `4314226`
showed scanning as the largest measured preprocessing substage on all
three workloads. Reuse directive offsets from line classification,
the size from the open header's metadata and positive angle-include
searches within the current translation unit. Quoted and `include_next`
searches depend on the including directory and still run separately.
Retain all incremental search checks. Common system declaration prefixes
go straight to the type probe. Macro expansion still runs in context.

Compare the same commands in alternating order on CPU 4. After a warm-up,
use 100 pairs for stdio and eight for each real program, one fresh object
per process. Run again with `--stats` and sum the profiler's stages per
build. Each cell gives before / after medians in milliseconds.

| Stage | stdio | Lua | SQLite |
|---|---:|---:|---:|
| Wall, stats off | 5.718 / 5.752 | 764.097 / 625.139 | 354.238 / 395.983 |
| Preprocessing | 2.974 / 2.438 | 489.467 / 481.254 | 182.876 / 180.941 |
| Header lookup | 0.212 / 0.166 | 33.709 / 30.619 | 4.005 / 2.789 |
| Header read | 0.227 / 0.221 | 37.663 / 35.718 | 4.048 / 3.405 |
| Scanning | 0.597 / 0.551 | 112.673 / 111.161 | 65.081 / 58.786 |
| Directives | 0.371 / 0.362 | 74.506 / 77.648 | 11.845 / 10.897 |
| Macro expansion | 0.100 / 0.099 | 75.833 / 82.244 | 19.562 / 18.744 |
| System declarations | 0.213 / 0.208 | 30.770 / 30.997 | 5.127 / 6.387 |

Lookup and scanning medians fell on every workload. Wall results were
mixed, particularly on SQLite. The profiler's separate 120-round stdio
trial also favoured the previous build in 66 pairs. All 37 sources
matched for `-E`, diagnostics and object bytes with and without stats.
[Runtime checks](tools/real_programs.py) passed for Lua and SQLite.

#### Step 70 integer expressions

Use `tools/random_programs.py --emit 1 --functions 3000` and profile
the generated input and SQLite separately. Sampling with
`gprofng collect app -l 0 -p hi` over 18 compilations of each pointed
to primary and binary expression parsing for the generated source.
SQLite spent more of its time in the preprocessing stream. Use the
stage timers for comparisons, as the sampling runs had few ticks.

Recognise short decimal integers and ordinary local `int` variables
before the general literal and builtin paths. Keep octal, suffixed and
wider constants, bit-fields and visible typedefs on their existing
paths. Avoid descending into a postfix chain unless a suffix follows.
Emit simple operands directly, including 32-bit local loads. The same
instructions and evaluation order are preserved.

Repeat the [step 69 pairs](#step-69-system-header-processing) with
`7b1104d` as the reference and eight pairs for the generated program.
Times are median milliseconds per build before / after. The last column
uses 15 additional alternating pairs without stats, summing child user
CPU time with `getrusage` on CPU 4.

| Input | Parsing | Machine code | Wall, stats off | User CPU |
|---|---:|---:|---:|---:|
| Generated 3,000 | 227.218 / 205.645 | 39.793 / 36.099 | 283.172 / 282.061 | 286.488 / 260.121 |
| stdio | 0.139 / 0.141 | 0.009 / 0.009 | 5.713 / 5.899 | — |
| Lua | 75.821 / 97.400 | 4.873 / 7.037 | 600.359 / 594.493 | 490.383 / 420.618 |
| SQLite | 179.083 / 161.363 | 20.233 / 24.984 | 394.761 / 404.931 | 334.841 / 339.639 |

Generated parsing and emission medians fell. Results varied on real
inputs, with higher SQLite wall and user CPU medians. All 38 sources
matched for preprocessing, diagnostics and object bytes. The regression
suite checks mixed gcc objects including variadic arguments and records.

#### Step 71 serial verification

Repeat the [step 62 serial command](#step-62-reproducible-baselines)
twice on commit `d916b16`, CPU 4 and the same toolchains. Use one
compiler process per source, no cache, a warm-up and eight rotating
rounds. Sum the object compilation times within each build. Link and
verify the programs separately. All program checks passed, including
cross-reading Lua bytecode and SQLite databases.

Median milliseconds with minimum and maximum in parentheses.

| Input | Run | kqcc | tcc | gcc -O0 | clang -O0 |
|---|---|---:|---:|---:|---:|
| Return 42 | A | 3.050 (2.236–5.552) | 3.374 (2.303–8.734) | 33.131 (23.504–53.070) | 62.736 (48.526–104.212) |
| Return 42 | B | 2.147 (1.663–3.407) | 2.257 (1.620–3.863) | 26.082 (21.980–42.792) | 49.453 (42.805–51.919) |
| stdio | A | 9.772 (5.371–28.864) | 6.681 (3.186–10.970) | 49.806 (26.357–92.988) | 84.069 (66.695–161.073) |
| stdio | B | 4.738 (3.744–9.734) | 4.140 (3.383–8.475) | 30.254 (22.814–53.127) | 52.514 (48.175–79.780) |
| Generated 3,000 | A | 247.157 (214.099–499.032) | 272.036 (215.897–575.311) | 28568.849 (27378.270–31134.592) | 8326.487 (7655.577–10244.890) |
| Generated 3,000 | B | 313.781 (223.925–629.811) | 262.443 (211.469–302.630) | 30400.004 (27876.513–31651.248) | 8915.736 (7586.808–9880.215) |
| Lua | A | 613.573 (541.297–735.459) | 309.661 (237.278–427.755) | 3442.095 (3013.456–4623.848) | 3534.409 (2919.684–4198.517) |
| Lua | B | 720.801 (562.137–994.627) | 357.521 (286.759–402.037) | 3637.614 (3413.455–3986.140) | 4026.219 (3040.661–4275.368) |
| SQLite | A | 402.891 (264.319–502.685) | 162.344 (130.143–216.482) | 8314.692 (6774.069–9297.052) | 3498.655 (3035.216–4201.533) |
| SQLite | B | 439.738 (354.283–781.850) | 202.511 (145.070–610.007) | 8822.621 (7755.963–12593.353) | 3481.763 (3066.468–5925.237) |

Return 42 beat tcc in both runs. The generated case beat tcc in A
and lost in B. The other three lost twice. That gives one repeat win
against the goal of three including both Return 42 and the generated
case. kqcc beat gcc and clang at `-O0` on all five inputs twice.
These are compile times on a shared VM. They say nothing about the
execution speed of the resulting binaries.

#### Step 72 Makefile compatibility

Use `CC=kqcc` with the upstream Lua 5.4.8 Makefile in a fresh source
tree. Its default Linux recipe requests unsupported optimisation, gcc
warning groups and dynamic symbol export. Build the ordinary targets
with explicit flags instead.

```sh
make -C lua-5.4.8/src -j2 CC=kqcc \
  CFLAGS='-std=c11 -O0 -MMD -MP -DLUA_COMPAT_5_3 -DLUA_USE_LINUX' \
  SYSLIBS=-ldl all
cd lua-5.4.8/src
echo 'print(42)' >check.lua
./luac -o check.luac check.lua
./lua check.luac
```

All 34 objects and dependency files were produced. The interpreter
reported Lua 5.4 and the compiled script printed 42. Lua's Makefile
already lists prerequisites. Exporting symbols for external Lua modules
with `-Wl,-E` remains unsupported.

Two more object rules were tested in copies of the configured step 62
trees, keeping their generated configuration and include flags.

- Git 2.49.0 built `abspath.o` with `COMPUTE_HEADER_DEPENDENCIES=yes`,
  `-MF ./.depend/abspath.o.d -MQ abspath.o -MMD -MP` and the harness
  definitions in `ALL_CFLAGS` with `-std=c11 -O0`. Keep `GIT-CFLAGS`
  fixed with `make -o GIT-CFLAGS`. A second make left the object alone.
  Touching `git-compat-util.h` triggered a rebuild.
- Redis 7.2.7 built `adlist.o` with `-MMD` and produced `adlist.d`
  listing the source, `adlist.h` and `zmalloc.h`. Keep the configured
  prerequisites with `-o .make-prerequisites -o persist-settings`.
  Override `FINAL_CFLAGS` with `-O0 -std=c11` and the harness's
  definitions and include directories.

These two checks cover object rules only. The full builds still use
the [large-program harness](tools/large_programs.py). Run
`cargo test make_dependencies` to compare against gcc, including
spaces, dollar signs, phony rules and mixed raw and quoted targets.

#### Step 73 compression programs and diagnostics

Unpack [zlib 1.3.1](https://zlib.net/fossils/zlib-1.3.1.tar.gz) and
[bzip2 1.0.8](https://sourceware.org/pub/bzip2/bzip2-1.0.8.tar.gz).
From the repository root, run the [compression checks](tools/compression.py).

```sh
cargo build --release --locked
python3 tools/compression.py /path/to/zlib-1.3.1 /path/to/bzip2-1.0.8
```

The script compiles unmodified sources in one invocation per project
and compiler, with `-std=c11 -O0 -I. -D_DEFAULT_SOURCE`. Build outputs
and test files go in temporary directories. kqcc links its own binaries.

| Project | Sources | Additional flag | Result against gcc |
|---|---:|---|---|
| zlib example | 16 | `-DHAVE_UNISTD_H` | Matched stdout, stderr and successful exit including seek, sync and dictionary checks |
| bzip2 | 8 | `-D_FILE_OFFSET_BITS=64` | Matched all three upstream compressed files and decoded bytes, including small-memory decoding for sample 3 |

Without the relevant headers and feature macros, zlib's `gzread.c`
failed on `read` at line 22, column 15 and bzip2's `bzip2.c` on
`fileno` at line 369, column 18. The reduced [read](tests/errors/posix_read.c)
and [fileno](tests/errors/posix_fileno.c) tests require the call location
and a header hint. [The positive case](tests/run/posix_declarations.c)
uses POSIX declarations explicitly. The harness also checks a remapped
header name and line number with and without incremental compilation.
The compiler still rejects calls without a usable declaration.

#### Step 74 tagged release builds

Run [the packaging script](tools/release.sh) from the repository root
with Git, Bash, GNU tar, gzip, coreutils and Docker on x86-64 Linux.
The local tag must exist and match the compiler version. The output
directory receives a compressed archive and a SHA-256 file only after
both clean-system tests pass.

```sh
tools/release.sh v0.1.0 target/dist
(cd target/dist && sha256sum --check *.sha256)
```

The script feeds `git archive` of the resolved commit to a pinned
Rust 1.85.1 Debian 12 builder. Cargo uses the committed lockfile with
`--frozen`. Containers run unprivileged with networking disabled and no
host directory mounts. Docker may need to pull the images first.
Each archive includes the compiler, licence, README, changelog, security
policy, sample program and a BUILDINFO file naming the revision and
builder. Archive order, ownership, permissions and timestamps are
normalised. The checksum detects damage in transit.

The trial tag was confined to a disposable clone. The script rejected
a missing tag and an invalid name. The extracted compiler passed its
version check, dependency generation, object restoration, linking and
program execution on Debian 12 and 13 slim images. The highest required
glibc symbol version in the trial binary was 2.34.

#### Step 75 release verification

For [v0.1.0](https://github.com/KaroqDave/CompilerKQ/releases/tag/v0.1.0),
start with the [setup checks](CONTRIBUTING.md#setup) on stable and Rust 1.85.
Build both profiles before running the standalone tests.

```sh
cargo build --locked
cargo build --release --locked
python3 tools/test_benchmark.py
python3 tools/random_programs.py --count 2000
python3 tools/malformed_inputs.py --kqcc target/debug/kqcc
python3 tools/malformed_inputs.py --kqcc target/release/kqcc
python3 tools/check_alignment.py tests/run/calls.c tests/run/stack_arguments.c
```

The final review covered compiler changes through `123c36d` and
packaging through `21a2121`. Both Rust toolchains passed 13 unit and
76 integration tests. The benchmark tools passed 13 tests. All 2,000
generated programs agreed with gcc. Each compiler profile handled
5,000 malformed inputs without crashing. The debugger found all 59
function entries aligned.

Lua 5.4.8 and SQLite 3.50.4 passed the [cross-compiler checks](tools/real_programs.py).
The [zlib and bzip2 tests](#step-73-compression-programs-and-diagnostics)
also passed. The final `--profile-cache` check reused the configured
[step 62 trees and compiler arguments](#step-62-reproducible-baselines).
Object bytes and diagnostics matched clean builds in every case.
The table counts whole objects restored from cache. Each edit starts
from the original populated cache.

| Project | Sources | Unchanged | One source edited | Shared header edited |
|---|---:|---:|---:|---:|
| Git | 406 | 406 | 405 | 0 |
| Redis | 137 | 137 | 136 | 78 |
| BusyBox | 571 | 571 | 570 | 5 |

For performance, use the two [incremental](#step-67-incremental-verification)
and [serial](#step-71-serial-verification) comparisons on their recorded
revisions. The final correctness checks do not replace those timings.
The [open goals](TODO.md#open-performance-goals) include the tcc
comparison and shared-header rebuild times for Git and BusyBox.

After review, tag the tested commit, follow the
[packaging procedure](#step-74-tagged-release-builds) and verify that
the archive's `BUILDINFO` matches the tag. Publish the archive and
checksum together. Test the [installation commands](https://github.com/KaroqDave/CompilerKQ/blob/v0.1.0/README.md#install-v010)
with the downloaded files.

#### Step 76 release baselines

We built the `v0.1.0` tag (`9fb0487`) and repeated the
[step 62 procedure](#step-62-reproducible-baselines) twice on logical CPU 4
of an AMD Ryzen 9 9950X3D running Ubuntu 24.04 under WSL2. The kernel
was Linux 6.18.58.1-microsoft-standard-WSL2, with glibc 2.39, Python
3.12.3, rustc and Cargo 1.101.0, gcc 13.3.0, clang 18.1.3 and tcc
0.9.27 (Ubuntu build `0.9.27+git20200814.62c30a4a-1`).

Export the tag to the Linux filesystem and unpack the [Lua and SQLite
sources](CONTRIBUTING.md#real-programs) and [three project releases](#git-redis-and-busybox)
alongside it. Set `work` to the absolute path of that directory and run
the following from the repository.

```sh
set -e
mkdir "$work/kqcc"
git archive v0.1.0 | tar -xC "$work/kqcc"
cd "$work"
(cd kqcc && cargo build --release --locked --target-dir target)
for run in A B; do
    taskset -c 4 kqcc/tools/benchmark.py --runs 8 \
        --lua-src lua-5.4.8/src --sqlite-src sqlite-amalgamation-3500400
    taskset -c 4 kqcc/tools/large_programs.py -j2 --measure \
        git-2.49.0 redis-7.2.7 busybox-1.37.0
done
```

These commands assume installed compilers. For the serial runs here,
clang and tcc came from Ubuntu packages extracted under `$work/compilers`.
We put their `usr/bin` first on `PATH` and set `LD_LIBRARY_PATH` to their
`usr/lib/x86_64-linux-gnu` directory. In a copy of `benchmark.py`, we
passed `-B$LD_LIBRARY_PATH/tcc` to tcc and supplied
`$LD_LIBRARY_PATH/tcc/libtcc1.a` directly to the linker because
`tcc -print-search-dirs` reported the system installation path.

Each case had one warm-up and eight timed rounds with rotating order.
The serial comparison used one process per source with caching off.
The table gives median milliseconds with minimum and maximum in
parentheses. Linking and output checks ran outside the timer.

| Input | Run | kqcc | tcc | gcc -O0 | clang -O0 |
|---|---|---:|---:|---:|---:|
| Return 42 | A | 0.825 (0.792–0.902) | 0.960 (0.929–1.078) | 8.058 (7.765–8.561) | 15.406 (14.750–16.479) |
| Return 42 | B | 0.761 (0.722–0.803) | 0.933 (0.842–0.993) | 7.542 (7.127–7.870) | 14.663 (14.395–15.060) |
| stdio | A | 1.998 (1.943–2.135) | 1.667 (1.649–1.797) | 10.304 (10.052–11.472) | 18.062 (17.221–18.638) |
| stdio | B | 1.880 (1.826–1.976) | 1.552 (1.455–1.647) | 9.490 (9.001–9.601) | 16.430 (15.951–16.911) |
| Generated 3,000 | A | 108.943 (102.078–116.594) | 100.174 (96.315–110.032) | 7926.271 (7727.726–8608.488) | 2511.942 (2336.288–2705.168) |
| Generated 3,000 | B | 109.324 (104.647–114.604) | 101.620 (96.129–110.763) | 8140.398 (7927.196–8735.049) | 2507.448 (2416.147–2681.426) |
| Lua | A | 197.083 (195.249–200.034) | 110.247 (108.715–112.280) | 1014.448 (1004.478–1043.844) | 922.215 (904.935–962.254) |
| Lua | B | 207.563 (197.121–214.474) | 118.003 (116.175–120.085) | 1073.127 (1041.789–1093.988) | 982.689 (919.211–1016.653) |
| SQLite | A | 127.797 (117.629–128.229) | 67.198 (61.416–68.868) | 2463.536 (2318.179–2499.446) | 930.821 (860.522–945.821) |
| SQLite | B | 127.141 (121.743–137.208) | 69.183 (62.580–74.445) | 2461.530 (2392.067–2597.145) | 934.853 (868.796–982.504) |

All five program checks passed twice, including cross-reading Lua
bytecode and SQLite databases. kqcc beat gcc and clang at `-O0` on all
five inputs in both runs. It beat tcc only on Return 42. On the
generated input, kqcc took 8.8 ms longer than tcc in A and 7.7 ms
longer in B.

For the [project rebuilds](#step-50-measurements), each run started
with fresh project copies and caches. Git, Redis and BusyBox used
406, 137 and 571 serial compiler invocations per build respectively.
Each [edit](tools/rebuilds.py) started from the same warm cache as the
unchanged build. The source edits changed one object apiece. The
header edits changed 406 Git objects, 4 Redis objects and 566 BusyBox
objects in both runs. All object bytes and diagnostics matched clean
builds of the same inputs. All three projects passed the gcc smoke
comparisons twice with every target C object compiled by kqcc.

Times are median seconds with minimum and maximum in parentheses.
Change is relative to the clean median for that project and run.
A separate `--stats` pass measured peak RSS per process in MiB,
cache size in decimal MB and total functions reused. Restoring a
whole object skips function lookups, so an unchanged build can
report zero reused functions.

| Project | Run | Build | Median (range) | Change | Peak RSS | Cache MB | Reused functions |
|---|---|---|---:|---:|---:|---:|---:|
| Git | A | clean | 7.103 (6.575–7.876) | +0.0% | 10.38 | 0.00 | 0 |
| Git | A | populate cache | 9.066 (8.318–9.412) | +27.6% | 14.55 | 333.77 | 0 |
| Git | A | unchanged | 2.226 (1.888–2.303) | -68.7% | 5.95 | 333.77 | 0 |
| Git | A | source edit | 2.141 (1.943–2.301) | -69.9% | 12.16 | 333.77 | 243 |
| Git | A | header edit | 8.930 (7.917–9.564) | +25.7% | 14.98 | 366.36 | 66,189 |
| Git | B | clean | 6.735 (5.899–7.456) | +0.0% | 10.45 | 0.00 | 0 |
| Git | B | populate cache | 8.157 (7.892–8.976) | +21.1% | 14.61 | 333.77 | 0 |
| Git | B | unchanged | 1.956 (1.695–2.239) | -71.0% | 5.89 | 333.77 | 0 |
| Git | B | source edit | 1.936 (1.788–2.303) | -71.3% | 12.16 | 333.77 | 243 |
| Git | B | header edit | 8.055 (7.502–9.208) | +19.6% | 15.03 | 366.36 | 66,189 |
| Redis | A | clean | 1.620 (1.462–1.766) | +0.0% | 11.63 | 0.00 | 0 |
| Redis | A | populate cache | 1.896 (1.654–2.030) | +17.0% | 14.33 | 72.09 | 0 |
| Redis | A | unchanged | 0.476 (0.448–0.530) | -70.6% | 6.64 | 72.09 | 0 |
| Redis | A | source edit | 0.517 (0.462–0.541) | -68.1% | 15.65 | 72.09 | 260 |
| Redis | A | header edit | 1.491 (1.381–1.582) | -8.0% | 14.62 | 73.12 | 6,027 |
| Redis | B | clean | 1.768 (1.676–1.872) | +0.0% | 11.67 | 0.00 | 0 |
| Redis | B | populate cache | 2.092 (1.821–2.170) | +18.3% | 14.33 | 72.09 | 0 |
| Redis | B | unchanged | 0.530 (0.474–0.539) | -70.0% | 6.64 | 72.09 | 0 |
| Redis | B | source edit | 0.571 (0.556–0.590) | -67.7% | 15.60 | 72.09 | 260 |
| Redis | B | header edit | 1.661 (1.591–1.679) | -6.1% | 14.60 | 73.12 | 6,027 |
| BusyBox | A | clean | 10.646 (9.202–11.568) | +0.0% | 25.98 | 0.00 | 0 |
| BusyBox | A | populate cache | 12.390 (10.730–12.998) | +16.4% | 28.84 | 319.85 | 0 |
| BusyBox | A | unchanged | 3.022 (2.623–3.441) | -71.6% | 5.64 | 319.85 | 0 |
| BusyBox | A | source edit | 3.053 (2.530–3.464) | -71.3% | 15.28 | 320.19 | 325 |
| BusyBox | A | header edit | 12.659 (11.234–13.661) | +18.9% | 29.53 | 322.19 | 17,872 |
| BusyBox | B | clean | 9.876 (9.285–11.398) | +0.0% | 25.89 | 0.00 | 0 |
| BusyBox | B | populate cache | 11.222 (10.691–13.506) | +13.6% | 28.87 | 319.85 | 0 |
| BusyBox | B | unchanged | 2.971 (2.742–3.170) | -69.9% | 5.64 | 319.85 | 0 |
| BusyBox | B | source edit | 2.993 (2.677–3.382) | -69.7% | 15.26 | 320.19 | 325 |
| BusyBox | B | header edit | 12.084 (11.282–13.666) | +22.4% | 29.26 | 322.19 | 17,872 |

Unchanged builds saved 68.7–71.6% and single-source edits saved
67.7–71.3% across the two runs. Both fall short of the 85% and 80%
[goals](TODO.md#open-performance-goals). Only Redis stayed within
5% of clean time after a shared-header edit in both runs. Use these
measurements for comparisons on this machine. The earlier
[incremental](#step-67-incremental-verification) and
[serial](#step-71-serial-verification) results used a different VM
and toolchain.

#### Step 77 incremental profiles

`--stats` now divides whole-object validation into cache reads,
checksums, header lookups and header reads. We profiled `5c7a721` with
those timers on the [step 76 machine](#step-76-release-baselines) using
[`--profile-cache`](#step-54-cache-profiles), one project per CPU. Times
are summed milliseconds from a single pass per build, so compare the
large differences only.

An unchanged build spends almost all its measured time in validation.
Three quarters of that goes to repeating header lookups and rereading
headers that have not changed.

| Unchanged build | Git | Redis | BusyBox |
|---|---:|---:|---:|
| Whole-object validation | 1,476 | 314 | 2,035 |
| Repeat header lookups | 624 | 162 | 948 |
| Read current headers | 428 | 72 | 553 |
| Read cached records and headers | 236 | 46 | 297 |
| Checksums | 63 | 13 | 85 |
| Write outputs | 26 | 7 | 27 |

A shared-header edit repeats nearly all the preprocessing of a clean
build and adds cache work. Each cell shows the edit against the clean
build.

| Shared-header edit | Git | Redis | BusyBox |
|---|---:|---:|---:|
| Preprocessing | 5,902 / 5,117 | 886 / 1,133 | 8,563 / 8,049 |
| Header reads | 1,148 / 530 | 125 / 91 | 1,433 / 723 |
| Scanning and tokenising | 968 / 1,324 | 159 / 279 | 1,378 / 1,915 |
| Directives | 1,282 / 873 | 165 / 165 | 2,280 / 1,888 |
| Parsing | 1,118 / 1,116 | 226 / 265 | 1,196 / 1,088 |
| Machine code | 3 / 53 | 0 / 10 | 3 / 15 |
| Function cache | 325 / 0 | 19 / 0 | 361 / 0 |
| Whole-object validation and write | 381 / 0 | 145 / 0 | 627 / 0 |

Git and BusyBox lose time in three places.

- The persistent header cache costs more than it saves. It reads both
  the header and its saved tokens. When populating the cache, reading
  and scanning took 2,052 ms on Git against 1,854 ms in a clean build,
  413 against 369 on Redis and 2,954 against 2,638 on BusyBox.
- Recording an object rereads every stored header of 4 KiB or more to
  compare it. This shows up as extra time in directives.
- Restoring functions saves little because code generation takes only
  53 ms of Git's clean build. Reading, validating and writing the
  function cache takes longer than that.

#### Step 78 header reads

Object records now list each fact the preprocessor relied on once: paths
that were not files, paths that were, and a 128-bit digest and metadata
stamp for each header it read. The stamp holds the device, inode, size
and modification and change times. Programs can set a modification time
but not a change time, so an edit that restores the old modification
time is still noticed.

Two writes within the clock's resolution can share a change time. kqcc
only trusts a stamp when the header last changed more than two seconds
before it was read, and only on local filesystems whose kernel driver
maintains change times. Otherwise it compares the digest. The next hit
stores a trusted stamp once enough time has passed.

Three costs from [step 77](#step-77-incremental-profiles) are gone.

- Records no longer keep copies of large headers. Recording an object
  does not reread them.
- The persistent token cache is removed. It read every system header
  twice and lost more time than it saved on all three projects.
- Cache writes remove the old entry before renaming the new one into
  place. Replacing a file on ext4 allocated and flushed its blocks
  immediately, which took 187 ms of Git's header edit instead of 34 ms.
  An interrupted write still leaves the previous entry.

The first header that changed ends the check before any path lookups.
Repeated quoted includes from one directory also reuse their result.

This comparison used the configured trees from step 77 with one warm-up
and five timed rounds per build, one project per CPU. All objects
matched clean builds. Times are median seconds.

| Project | Clean | Unchanged | Source edit | Header edit | Cache MB |
|---|---:|---:|---:|---:|---:|
| Git | 6.310 | 0.733 (-88.4%) | 0.758 (-88.0%) | 6.746 (+6.9%) | 217.1 |
| Redis | 1.465 | 0.220 (-85.0%) | 0.243 (-83.4%) | 1.265 (-13.6%) | 53.9 |
| BusyBox | 8.910 | 1.009 (-88.7%) | 1.032 (-88.4%) | 9.565 (+7.4%) | 154.9 |

The [stamp tests](tests/suite.rs) write a header 20 times in quick
succession, restore its modification time, replace it by renaming and
turn it into a directory. The include-order tests from
[step 55](#step-55-whole-file-validation) still pass unchanged.

#### Step 79 KQ Replay

The profiles from [step 77](#step-77-incremental-profiles) put most
preprocessing time in headers. A multi-file build already shares their
tokens, but still ran every directive in each source file. The earlier
[replay](#step-61-kq-replay) needed a one-page user header made up of
numeric macros and simple typedefs. It applied to 52 of 153,024
repeated BusyBox includes.

kqcc now records a header while the first source file processes it. The
recording holds the macros the header tested and their definitions, the
macros it defined and undefined, and the tokens of its declarations.
Another source file applies the changes at once if every tested macro
has the same definition or is still undefined. An `#if` also depends on
each macro its operands expand to.

Recording stops before the first line that depends on more than macro
state. Nested includes, redefinitions, warnings, macro expansions in
declarations and `##` or `__has_include` in a condition all stop it.
System declarations stop it too because they pass through a filter that
depends on the types of each source file. A replay continues from that
line with the same guard and conditional state, so diagnostics keep
their order and location.

This table compares one `-c -j1` invocation per project before and after
the change, using the largest group of sources with the same flags. Each
cell is the median of five wall times in milliseconds. All objects
matched.

| Project | Files | Before | After | Headers replayed |
|---|---:|---:|---:|---:|
| Git | 362 | 4,160 | 3,825 (-8.1%) | 78,037 |
| Redis | 93 | 1,006 | 937 (-6.8%) | 11,658 |
| BusyBox | 567 | 6,503 | 5,619 (-13.6%) | 105,309 |

Builds with one source per invocation do not share headers and are
unaffected. The [condition tests](tests/suite.rs) replay
[one header](tests/run/pp/replay_config.h) under 11 macro environments
and compare objects and diagnostics with separate compilations.

#### Step 80 Declaration dependencies

KQ Capsule used to accept only added or removed scalar declarations
whose names appeared nowhere else in the file. It now
[follows an edit](src/codegen/edits.rs) through the declarations. A
changed record affects the typedefs that name it, then the objects,
prototypes and records that use those typedefs. A function is parsed
again if its body or signature uses an affected name. Every other body
keeps its code.

The walk covers records, enumerations, typedefs, prototypes, function
signatures and objects without an initialiser, including several
declarators in one declaration. It returns to earlier declarations when
an edit completes a record that they already pointed to. kqcc parses the
remaining functions if an edit could move static data, affects a body
that later code depends on or has an unknown form. It also stops after
32 changed declarations.

These builds added a prototype with parameters or a record field to a
shared header in each project. The counts are function bodies that had
to be parsed because of a declaration change. Every object matched a
clean build.

| Project | Edit | Before | After | Bodies reused across the edit |
|---|---|---:|---:|---:|
| Git | prototype | 24,584 | 0 | 24,277 |
| Git | field in `oid_array` | 2,771 | 455 | 2,316 |
| Redis | prototype | 2,911 | 0 | 2,911 |
| Redis | field in `redisDb` | 2,911 | 2,082 | 829 |
| BusyBox | prototype | 6,367 | 0 | 6,367 |
| BusyBox | field in `bb_uidgid_t` | 6,367 | 72 | 6,295 |

The effect on build time is small. Declarations from headers account for
most of the parsing time, and following an edit costs about as much as
parsing the bodies it saves. In single timing rounds, the prototype edits
took between 17% less time and 5% more than a clean build. The field
edits took between 77% less and 7% more, depending on how many files
include the header.

Run `cargo test capsules`. The tests apply 15 edits to
[one header](tests/run/pp/capsule_layout.h) in both directions, as raw
source and as expanded tokens, and check how many bodies are skipped.
Others cover completed records, prototype-scoped tags and static data
that moves.

#### Step 81 Restored dependency files

A `-MMD` build used to compile every time, because an object record did
not say which headers belong in the Make rule. Records now list the user
headers in the order they were opened, whether or not that build asked for
dependencies. After a hit, kqcc renders the rule from that list with the
current output name, `-MF` path, targets and `-MP` setting. An edited or
newly found header makes the record invalid, so the new list comes from a
normal compilation.

These are medians of two rounds with `-MMD -MP -MF`, one process per
source on one core per project. The projects ran at the same time.

| Project | Clean, s | Unchanged, s | Change |
|---|---:|---:|---:|
| Git | 6.337 | 0.689 | -89.1% |
| Redis | 1.452 | 0.202 | -86.1% |
| BusyBox | 8.693 | 0.943 | -89.1% |

`cargo test restored_objects` compares the object and rule with a clean
build for each naming option. It also covers a missing dependency file,
header edits that add or replace a dependency, new search paths and an
attempt to write the rule over a header.

#### Step 82 Cache size

A cache directory holds up to four files for each source: an object
record, a function snapshot, its latest changes and an optional Ripple
trace. Until now nothing removed them, and entries for deleted sources
stayed forever.

- `--cache-report <dir>` prints disk use for each kind of entry, the
  entries that no current source can use and how many objects were
  restored since the directory was created.
- `--cache-limit <size>` applies to a build or to a cleanup. When a build
  writes an entry and the directory is over the limit, it removes whole
  sources in order of last use until 90% of the limit is left. Using an
  entry updates its time at most once an hour.
- `--cache-clean <dir>` removes entries for missing sources, entries from
  other kqcc builds, formats from v0.1.0 and interrupted writes older
  than a day.

Sizes count disk blocks. A build that restores every object doesn't scan
the directory. The restored count comes from one short line that each
build appends to `kqcc-usage`. Concurrent cleanups can lose a few lines.

Cleaning needs no lock. Every entry is complete when it appears under its
name, and removing one only causes a cache miss. Cleanup ignores symbolic
links and any name that kqcc doesn't write. It also keeps an entry that
is an input of the same build.

`cargo test cache_` covers the order of removal, names that kqcc doesn't
own, shared headers and invalid options. One test runs four builders with
different limits next to a constant cleanup and compares every object
with a clean one.

#### Step 84 Startup and allocation

Each row is the median of at least 400 runs on one core. Commands
alternated, and the output went to an ext4 volume. The profile covers
the step 82 compiler and the changes that came out of it.

| Command | Before, ms | After, ms | Page faults before | After |
|---|---:|---:|---:|---:|
| Empty static C program | 0.29 | 0.29 | 29 | 29 |
| `kqcc --version` | 0.56 | 0.38 | 87 | 81 |
| Return 42 | 0.66 | 0.48 | 97 | 92 |
| stdio | 2.95 | 1.64 | 803 | 303 |

Startup is a fixed cost. The dynamic loader took most of it, so release
binaries are now static. That grows the file from 1.73 MB to 2.96 MB.
Compiling and writing Return 42 takes another 0.1 ms. A position-dependent
binary and `panic=abort` made no measurable difference.

The stdio program spent nearly half its time reading all 2.1 MB of
`libc.so.6`. kqcc now [reads only its symbol tables](src/linker/library.rs)
and looks up each import in the library's own hash table. All 286 test
programs linked to the same bytes as before.

Allocations grow slowly with the input because function trees are reused.
Generated programs of 30, 300 and 3,000 functions need 100, 605 and 5,580
allocations. Preprocessing headers allocates far more: 3,223 for stdio and
about 34,000 for an average Git source. [Small blocks](src/alloc.rs) now
come from chunks that the kernel maps in one call, with free lists for
each thread. Clean builds of Git, Redis and BusyBox took 5–10% less time.
Serving blocks above 64 KiB the same way used more memory and saved
nothing.

#### Step 90 GCC command lines

kqcc now accepts the command lines that Git, Redis, BusyBox and curl
pass to gcc. Options that need different code, such as `-fPIC`,
`-shared` and `-static`, are errors that give a reason. Options that
only ask for optimisation or describe what kqcc already does are
accepted and leave the object unchanged. The language modes, include
directories and dependency rules are compared with gcc in
`tests/options.rs`.

The linker finds libraries with `-l` and `-L`, reads the small linker
scripts that some libraries install, and combines objects with `-r`. It
also exports the program symbols that shared libraries define or use.
Before this change, a program with its own `malloc` did not replace the
one that libc calls internally.

These builds ran before step 93, through a wrapper that removed `-g`.
Git 2.49.0 built with `make` when OpenSSL, curl, expat, gettext and
Tcl/Tk were turned off. Seven of its test scripts passed. BusyBox 1.37.0
built and ran without its SHA assembly and `tc`. curl 8.11.1 built as a
static library and tool with `-D__TINYC__`, and redis-server 7.2.7 built
with the libc allocator. `redis-cli` and `redis-benchmark` did not link
because kqcc emits unused static inline functions. nginx 1.26.2 stops at
inline assembly, and CPython 3.13.1 at atomics and position-independent
code.

All 1,114 objects from the three project trees stayed byte-identical. A
comparison of 32,000 random changes to flags, sources and headers found
no difference between clean and incremental builds. About 7,300 of these
built successfully, and the others compared the errors.

In interleaved runs against the compiler before this step, the fastest
times were 0.575 ms and 0.581 ms for a one-line program, 1.651 ms and
1.644 ms for a hello-world build, 583 ms and 595 ms for 40 Git files,
and 528 ms and 519 ms for 40 BusyBox files (new first). Linking took
52.0 ms and 50.1 ms for Git, and 18.4 ms and 16.3 ms for BusyBox. The
median link times were closer, at 56.1 ms and 56.0 ms for Git and 21.1
ms and 20.8 ms for BusyBox. Other work was running on the machine, so
these differences are within the noise.

#### Step 93 line information with -g

With -g kqcc writes DWARF 5 line tables and an entry for each function.
Breakpoints by file and line or by function, next, step, finish and
backtraces work in gdb across source files, headers and #line sections.
The tests run the same gdb session on five programs: objects linked by
gcc, objects linked by kqcc, a direct build, a kqcc object next to one
from gcc, and a single file that includes both sources. In one test
program a backtrace at each of 162 instructions, including the first and
last of each function, reached main. In a SQLite build a breakpoint in
sqlite3VdbeExec showed all 16 frames up to main. Stepping through a
program with switch, goto, macros and nested loops visited the same
lines as with gcc -O0, except for calls on later lines of a multi-line
statement and the closing brace of main.

The built-in linker now relocates and joins the debug sections of its
inputs, including those from gcc. If there are any, it adds section
headers and symbols to the executable. An .interp section is needed too:
without it, strip reported success but left a program that could not
start.

Output without -g did not change. All 1,114 objects of Git (406), Redis
(137) and BusyBox (571) are byte-identical to those from the build
before this step, and so are 572 executables made from the 286 programs
in tests/run. With -g the machine code of those objects is the same,
readelf reports no problem in them, and the 286 programs behave as they
do without it. The objects grow from 21.5 to 26.6 MB for Git, 5.3 to 6.1
MB for Redis and 6.5 to 8.2 MB for BusyBox.

In interleaved runs on a shared machine, the generated 3,000-function
file took a median of 91.5 ms before this step, 91.4 ms after it and
97.2 ms with -g. SQLite took 83.6, 83.5 and 86.5 ms. Generated sources
can have a #line directive for each statement. With 40,000 of them, a
linear search for each row took 210 ms in total; a binary search takes
24 ms, against 21 ms without -g.

Keeping the debug sections of gcc objects has a price. Linking 20 such
objects with 60,000 functions took a median of 42.5 ms instead of 24.9
ms, and the executable grew from 4.1 to 11.7 MB. Without debug
information that link took 21.2 ms, 20.9 ms before, and gave the same
file.

Whole-object reuse works with -g. Cached functions are not used, since
an edit can move their lines without changing their code. In single
timings, an edit that appended a function to SQLite took 101 to 104 ms
with -g and 89 to 93 ms without, and an unchanged rebuild took 18 and 16
ms. In 1,800 random steps that edited lines, #line directives and
headers and changed options, incremental and clean builds gave the same
bytes and diagnostics. Linking 3,000 mutated copies of a gcc object with
debug information caused no crash.

#### Step 94 type qualifiers

kqcc used to parse const, volatile and restrict and drop them. They are
now part of the type. The interned type index keeps them in its top
three bits, and a parsed expression keeps those of the object it names
in spare bits, so a parser result is still 16 bytes. Qualifiers of an
array belong to its elements.

Assignment, compound assignment and increments of a const object are
errors, as is assigning a record that has a const member at any depth.
Redeclarations, `_Generic`, typeof and conditional operands compare or
combine qualifiers mostly as gcc does. Two cases follow clang instead:
writing to a const bit-field is an error, and qualifiers on a function
type made through a typedef are dropped. Pointer conversions that
discard qualifiers are still accepted, since gcc only warns about them.

The new script `tools/qualifiers.py` generates small files and compares
whether gcc 13 with `-std=c11`, clang 18 and kqcc accept them. In 40,000
cases, kqcc agreed with both compilers in all 39,769 on which they agree
with each other: 21,604 accepted and 18,165 rejected. gcc and clang
disagreed on the other 231. A build with debug assertions gave no
differences in another 12,000 cases.

The objects of 406 Git, 137 Redis, 571 BusyBox and 34 Lua files and of
the SQLite engine and shell are byte for byte the same as before. A
check of 200 system headers, naming 25,701 functions one at a time,
found none that became unavailable.

The first version took 1.4% more instructions than the previous commit
on the generated 3,000-function file, mainly because the construction of
expression nodes was no longer inlined. After a second commit, that file
takes 0.55% fewer instructions than before the step and SQLite 0.67%
more. In 60 interleaved runs on one CPU, the median ratio of CPU time to
the commit before the step was 1.003 for the generated file, 1.008 for
SQLite and 0.999 for 60 Git files. A copy of the old binary gave ratios
from 0.990 to 1.004 in the same runs.

Adding a qualifier to a declaration, member, typedef or macro makes the
function cache parse the affected bodies again. Tests compare the errors
and objects of 13 such edits with clean builds, from raw and streamed
tokens and with shifted lines. A fuzzer with random qualifier edits
found no difference from clean builds in about 55,000 incremental
builds, which skipped 111,000 function bodies.

#### Step 91 warnings

kqcc reports 19 kinds of suspicious code under the names that gcc uses
and nearly in its words. `-Wall` enables 15 of them besides `#warning`,
which is always on, and `-Wextra` adds the remaining three. The parser
finds them while it reads a function. Only `-Wreturn-type` looks at the
finished syntax tree, to see whether control can reach the closing
brace.

Precision mattered more than number. With `-Wall -Wextra`, gcc 13.3 and
kqcc were compared over the 406 compile commands of Git, 137 of Redis
and 571 of BusyBox, for the warnings that kqcc implements. gcc reports
12 places and kqcc reports the same 12. These projects are almost clean,
so their sources were also changed at random: statements deleted,
operators and format directives replaced, parentheses and `return`
values removed. Of 2,505 changed files that gcc accepted, 27 did not
compile with kqcc and were left out. In the others gcc reported 3,970
warnings and kqcc 3,601, of which 3,542 were on the same line. The
reports that only kqcc had and that were inspected are real problems
placed on another line: gcc names the line in a macro's definition, or
the operator of a long expression. Most of what kqcc misses are format
strings that go through a function first, as in Git's `_("...")`.

kqcc does not define `__GNUC__`, so many projects define their attribute
macros as nothing. The first version would have reported every function
that ends in a call to Git's `die`. The preprocessor now remembers where
such an attribute disappeared, and the parser asks for it at the
declaration.

The project sources did not show every mistake. Small programs compared
with gcc found reports about conditions such as `n || (exit(1), 0)`,
switches over `sizeof`, `a && (b = 1);` and attributes that belong to a
parameter. Random option lists showed that `-Werror=<group>` missed some
members of a group.

A cached object keeps its warnings, and the chosen warnings are part of
its key. With a warning enabled, every function body is parsed again and
only its machine code comes from the cache. A test program edited
sources and headers at random, changed the options between builds and
compared about 61,000 incremental builds with clean ones. Messages, exit
status and objects were always the same, also for input with errors.

Without an option nothing is checked. The objects of all three projects
stayed identical byte for byte, with and without `-Wall`. `-Wall
-Wextra` adds about 1.5% to the time for a sample of 34 Git files and
11% for SQLite.

#### Step 92 clearer diagnostics

An error marks the whole token instead of one column, and a failed
conversion marks its whole expression and names both types. A name that
is spelt almost like another gets a suggestion. A note shows the earlier
declaration, the bracket that is still open, the line that lacks its
semicolon or the macro that hides the token.

None of this costs anything until an error is final. Names in the parser
are slices of the source, so the address of a name tells where it was
declared and no position has to be stored. Suggestions and notes are
worked out once, for the error that ends the compilation.

Colour is added when a message is printed. Cached warnings therefore
stay plain, and a log contains no escape sequences unless an option asks
for them.

Both steps together left the default path unchanged within the noise:
-1.5% on the Git sample and +0.45% on SQLite, as paired medians of 60
interleaved rounds with static builds. A static and a dynamic build must
not be compared here, because loading the dynamic one takes about 1% of
the time for a small file.

A comparison of the error positions in 1,150 project files, with an
undefined type in place of `int`, found one mistake while merging: an
error at a macro right after another token, as in `f(number a)`, pointed
at the function name. Source and tokens are now compared one by one to
find the place.

#### Step 95 GNU C support

Step 95 started from the recorded build commands of curl 8.11.1, nginx
1.26.2, CPython 3.13.1, Git and Redis with its dependencies, and sorted
the files kqcc rejected by the first error. Atomics, builtins,
attributes, wide strings and thread-local storage blocked nearly all of
them. The number of files that compile rose from 216 to 219 of 223 for
curl, from 105 to 118 of 118 for nginx, from 38 to 310 of 325 for
CPython and from 38 to 266 of 272 for Redis, jemalloc, Lua and hiredis.
Git stayed at 526 of 526. CPython was compiled with
`-D_Py_USE_GCC_BUILTIN_ATOMICS=1`, as its headers otherwise use the
builtins only under `__GNUC__`.

A thread-local object is a dereference of an address computed from the
thread pointer and an offset in a linker-filled slot, so every existing
load, store and atomic operation works on it unchanged. The built-in
linker writes the initial image and a `PT_TLS` header, and always runs
the dynamic loader for such programs. Code for a function that takes the
address of a label ends with the offsets of those labels. Static jump
tables therefore still resolve when an incremental build reuses the
code.

Comparing with gcc found one mistake in designated ranges before it was
committed: after `[2 ... 3].x = 6`, the next plain value belongs to
element 3, not element 2. A separate review found two more cases of
wrong code. Records with `_Atomic` floating members were passed in
integer registers, which broke calls between kqcc and gcc objects.
Strings in static character arrays ignored an `aligned` attribute above
16. The review also found that a misspelled enum tag was accepted
without a word, and that local enums could clash with a forward use of
the same tag. All of these are fixed and tested. Random edits over 5,600
incremental builds, and edited copies of 899 upstream files, gave the
same objects and messages as clean builds.

Before the review fixes, and linked by gcc, nginx (all 118 objects from
kqcc) served a page, and redis-server (all 93 objects) handled 20,000
SET commands and a Lua script. CPython with 176 of 180 objects from kqcc
ran 66 standard test files with 8,939 tests and the same results as the
gcc build. That mix needed one change to a private copy of CPython:
`pycore_tracemalloc.h` packs a struct only under `__GNUC__`, so the two
compilers otherwise disagree about its layout.

All 1,114 objects of the Git, redis-server and BusyBox trees stayed byte
for byte identical to those of k-88a. In interleaved runs the extensions
used 1.003 times the CPU time of the base commit on Git and 1.004 on
Redis, and the review fixes added nothing measurable. Two builds of the
same sources differed by up to 2.6 percent, so smaller differences mean
little. The supplied k-88a binary was about 2 to 3 percent faster, and
the base commit already showed about 2 percent of that.

#### Step 96 upstream makefiles

kqcc builds all six projects with their own makefiles and `make -j8`,
without changes to their sources. Git and nginx need no kqcc-specific
option. All programs are linked by kqcc.

| Project | Adjustments for kqcc |
| --- | --- |
| Git 2.49.0 | none |
| nginx 1.26.2 | none |
| curl 8.11.1 | `--disable-shared` |
| BusyBox 1.37.0 | `CONFIG_SHA1_HWACCEL`, `CONFIG_SHA256_HWACCEL` and `CONFIG_TC` off |
| Redis 7.2.7 | `CC="kqcc -std=gnu11" CFLAGS=-fno-pic MALLOC=libc` |
| CPython 3.13.1 | see below |

The machine has no development files for OpenSSL, libcurl, expat, PCRE
and libpsl. The features that need them were turned off for both
compilers: `NO_OPENSSL=1 NO_CURL=1 NO_EXPAT=1 NO_GETTEXT=1 NO_TCLTK=1`
for Git, `--without-ssl --without-libpsl` for curl and
`--without-http_rewrite_module` for nginx. CPython was built with

```sh
./configure MODULE_BUILDTYPE=static --disable-test-modules \
  CC="kqcc -std=gnu11 -fno-pic -D_Py_USE_GCC_BUILTIN_ATOMICS=1"
make -j8 CCSHARED= EXTRA_CFLAGS="-D_GNU_SOURCE=1 -include string.h"
```

The same sources were also built with gcc 13.3, and both builds ran the
same tests:

| Project | Tests | kqcc | gcc |
| --- | --- | --- | --- |
| Git | complete suite, 1,022 files | 30,746 passed | 30,746 passed |
| curl | 1,304 tests that could run | 1 failed | 1 failed |
| CPython | 470 files, about 38,000 tests | 5 files failed | 3 files failed |
| BusyBox | its test suite | 951 passed, 1 failed | 951 passed, 1 failed |
| Redis | scripted commands, Lua, restart from its log, `redis-benchmark` | same output | same output |
| nginx | static, compressed, proxied and partial responses, 400 in parallel | same output | same output |

curl fails test 1542 with both compilers, and CPython fails `test_class`,
`test_compile` and `test_posix` with both. The two further CPython files
test its gdb extension, which needs the types and variables that `-g`
does not describe yet. Redis's own suite needs Tcl, which was not
installed, and the separate nginx test suite was not used.

The first attempts found gaps that are closed now:

- redis-cli did not link, because unused `static inline` functions stayed
  in the objects and called functions from files that are not part of it.
- curl passes an `int *` where an `unsigned int *` is expected. gcc only
  warns about that.
- BusyBox runs `strip` on its programs, which needs section headers.
- A curl test reads `-E` output line by line and failed on lines that
  broke inside a macro call.

What still needs an adjustment:

- Shared libraries and `-fPIC` are not supported. This is why curl, Redis
  and CPython need an option.
- jemalloc's configure script needs inline assembly and its source weak
  symbols, so Redis uses the allocator of the C library.
- BusyBox's SHA acceleration calls assembly code whose declarations
  depend on `__GNUC__`. Its `tc` does not compile with the kernel headers
  of this machine, with gcc either.
- The default `-std=c11` hides functions such as `mkstemp`, which gcc's
  default `gnu17` declares.
- CPython finds its atomic operations and includes `string.h` in one file
  only under `__GNUC__`, which kqcc does not define.

#### Step 97 10,000 random programs

`tools/random_programs.py` generated 10,000 programs (seeds 1,000,000 to
1,009,999). Each was built with kqcc, gcc 13.3 and clang 18.1 and gave the
same output and exit status with all three. No seed failed, so there was
nothing to reduce to a regression test. The run took two minutes on 32
threads:

```sh
tools/random_programs.py --count 10000 --seed 1000000 -j 20 --clang clang
```

Since step 76 the generator has learned atomics, thread-local storage,
computed `goto`, statement expressions, qualifiers, ranges in `case` and
in initialisers, and the GNU builtins that kqcc supports.

#### Step 98 cache and stability audit

The new script `tools/cached_edits.py` generates small projects and edits
them before every build: constants, macros, struct layouts, new and
removed functions, blank lines, mistakes, options and returns to earlier
versions. A quarter of the builds start with damaged cache files, and some
run several compilers on one cache while another cleans it. Every build is
compared with one without a cache: objects, dependency files, messages and
exit status.

| Check | Release build | Debug build |
| --- | --- | --- |
| Cached builds of edited projects | 8,000, none differ | 4,800, none differ |
| Malformed inputs | 40,000, no crash | 32,000, no crash |

About 70% of the edited projects compile; the others check that errors
are repeated correctly. To test the script itself, it ran with a compiler
that ignores the checksum of its function cache. It found differences in
11 of 64 projects.

Lua, SQLite, Git, Redis and BusyBox also passed `tools/real_programs.py`
and `tools/large_programs.py`, which compare their output with gcc builds
and check all four combinations of Redis database files.

#### Step 85 Headers and macros

Times come from `--stats` and are lower quartiles in milliseconds, 40
alternating rounds per input (200 for stdio). Both compilers are release
builds of their revisions on one core of the
[step 76 machine](#step-76-release-baselines). v0.1.0 is dynamic, as it
was released, and the new one static.

| Input | Stage | v0.1.0 | Now |
|---|---|---:|---:|
| SQLite | input read | 3.24 | 1.09 |
| SQLite | preprocessing | 51.36 | 46.47 |
| SQLite | scanning and tokenisation | 19.35 | 19.80 |
| SQLite | directives | 2.55 | 1.70 |
| SQLite | macro expansion | 5.20 | 4.47 |
| stdio | preprocessing | 1.07 | 0.96 |
| stdio | directives | 0.20 | 0.15 |

Names are hashed without SipHash, and kqcc looks up and reads headers
with fewer system calls. The check whether a file needs preprocessing at
all tests two bytes at a time. Scanning itself did not get faster.

The expanded tokens of about 1,150 source files from Git, Redis, BusyBox,
Lua and SQLite were compared before and after the last of these changes.
The tests cover source positions.

#### Step 86 Lexer and parser

Measured as in [step 85](#step-85-headers-and-macros).

| Input | Stage | v0.1.0 | Now |
|---|---|---:|---:|
| SQLite | parsing | 33.70 | 30.44 |
| SQLite | whole compiler | 97.62 | 84.50 |
| Generated 3,000 | parsing | 78.99 | 73.71 |
| Generated 3,000 | whole compiler | 105.82 | 91.58 |

Parsing includes lexing on demand. Parsed expressions are returned in
registers, local names are found faster, and rare expression forms moved
out of the function that handles names, numbers and parentheses. Most of
the rest comes from the [allocator](#step-84-startup-and-allocation) and
from huge pages for large blocks.

Huge pages cost memory. The peak for SQLite rose from 28.6 to 39.5 MB
and for the generated program from 23.2 to 24.1 MB. stdio went from 3.6
to 3.3 MB.

#### Step 87 Machine code

Measured as in [step 85](#step-85-headers-and-macros).

| Input | Machine code, v0.1.0 | Now |
|---|---:|---:|
| SQLite | 5.15 | 4.55 |
| Generated 3,000 | 15.86 | 13.75 |

Most of this is cheaper memory. The emitted code changed in one place:
records of up to 64 bytes are copied with plain moves, which makes
programs faster that pass small records by value.
[10,000 random programs](#step-97-10000-random-programs) agree with gcc
and clang, and the ABI tests link kqcc and gcc objects in both directions.

#### Step 88 Objects and linking

Measured as in [step 85](#step-85-headers-and-macros).

| Work | v0.1.0 | Now |
|---|---:|---:|
| SQLite, object | 0.94 | 0.24 |
| Generated 3,000, object | 2.58 | 0.26 |
| stdio, compile only | 1.77 | 1.46 |
| stdio, compile and link | 2.88 | 1.52 |

The last two rows are medians of 300 whole runs. Objects are built in
the buffer that already holds the code instead of a new one. Linking
reads only the symbol tables of shared libraries instead of whole files,
which cut it from about 1.1 to less than 0.1 ms.

Tests cover relocations, archives and dynamic imports. The
[release review](#step-99-performance-review) corrected eight cases that
involve shared libraries and gcc objects.

#### Step 89 Serial benchmarks

The [step 76 commands](#step-76-release-baselines) on the same machine,
with revision `9c67928` and the same Lua, SQLite, gcc, clang and tcc.
Each cell gives the median and range in milliseconds.

| Input | Run | kqcc | tcc | gcc -O0 | clang -O0 |
|---|---|---:|---:|---:|---:|
| Return 42 | A | 0.738 (0.699–0.783) | 0.973 (0.898–1.088) | 7.262 (7.089–7.970) | 16.124 (15.807–16.695) |
| Return 42 | B | 0.596 (0.591–0.656) | 1.023 (1.002–1.078) | 8.136 (7.810–8.216) | 16.548 (16.234–16.993) |
| stdio | A | 1.777 (1.704–1.845) | 1.676 (1.601–1.787) | 9.246 (8.905–9.926) | 18.238 (18.036–18.669) |
| stdio | B | 1.612 (1.537–1.680) | 1.676 (1.645–1.796) | 10.078 (9.669–10.381) | 18.255 (18.200–18.655) |
| Generated 3,000 | A | 96.022 (92.154–97.482) | 100.334 (99.480–158.060) | 8667.318 (8334.549–8853.584) | 2661.886 (2495.109–2890.075) |
| Generated 3,000 | B | 95.964 (91.956–103.118) | 98.446 (97.639–103.878) | 8275.305 (8077.142–8549.229) | 2432.379 (2394.673–2671.588) |
| Lua | A | 169.783 (167.388–181.653) | 115.857 (113.071–121.146) | 1104.144 (1067.992–1154.070) | 1021.825 (992.401–1063.339) |
| Lua | B | 168.108 (164.953–171.201) | 114.720 (112.679–115.818) | 1070.634 (1062.283–1077.758) | 1003.298 (993.938–1011.672) |
| SQLite | A | 115.394 (105.232–119.643) | 65.380 (64.426–66.488) | 2408.710 (2388.267–2600.352) | 920.186 (908.290–1278.332) |
| SQLite | B | 115.158 (108.421–162.558) | 65.760 (64.536–66.424) | 2400.941 (2372.662–2587.758) | 913.853 (911.741–1036.372) |

kqcc beat gcc and clang at `-O0` on all five inputs in both runs. It beat
tcc on Return 42 and the generated program twice, and on stdio only in B.
In A stdio took 0.1 ms longer, so the goal of three inputs in both runs
is missed. Lua takes 47% and SQLite 76% longer than with tcc. Compared
with step 76, kqcc needs 9–22% less time on every input.

Three things differ from step 76. kqcc is a static executable, as in the
v0.2.0 release. The serial runs used CPU 4 while the
[project builds](#step-99-performance-review) ran on other cores. tcc
found its files through a patched copy of `benchmark.py`, as before.

#### Step 83 Incremental builds

Unchanged builds of Git, Redis and BusyBox took 84.3–87.5% less time than
clean ones, and builds after an edit of one source 82.3–87.2% less. In
step 76 these were 69–72% and 68–71%. After an edit of a shared header,
Git took 3.9% and 3.7% longer than a clean build, BusyBox 7.3% and 5.1%
longer, and Redis about 19% less. v0.1.0 needed 19–26% longer on Git
and BusyBox.

Two goals are missed: Redis by less than a percentage point on unchanged
builds, and BusyBox on header edits. After such an edit nearly all of
BusyBox's objects change, so what remains is the cost of checking and
writing the cache.

[Step 99](#step-99-performance-review) has the table. Object bytes,
diagnostics and dependency files matched clean builds in every case.

#### Step 99 Performance review

Two runs of `large_programs.py --measure -j2` with revision `9c67928`,
with one warm-up and eight timed rounds each, as in
[step 76](#step-76-release-baselines). Each project had its own core.
Times are median seconds with the range in parentheses. Change is relative
to the clean build of the same run, peak memory is in MiB.

| Project | Run | Build | Median (range) | Change | Peak RSS | Cache MB | Reused functions |
|---|---|---|---:|---:|---:|---:|---:|
| Git | A | clean | 5.410 (5.294–5.709) | +0.0% | 16.68 | 0.00 | 0 |
| Git | A | populate cache | 6.156 (5.896–6.353) | +13.8% | 21.00 | 206.49 | 0 |
| Git | A | unchanged | 0.676 (0.656–0.879) | -87.5% | 5.14 | 206.49 | 0 |
| Git | A | source edit | 0.692 (0.680–0.770) | -87.2% | 16.57 | 206.49 | 243 |
| Git | A | header edit | 5.619 (5.506–5.861) | +3.9% | 19.16 | 206.49 | 66,189 |
| Git | B | clean | 5.230 (5.131–5.474) | +0.0% | 16.68 | 0.00 | 0 |
| Git | B | populate cache | 6.012 (5.752–6.117) | +15.0% | 21.00 | 206.49 | 0 |
| Git | B | unchanged | 0.666 (0.648–0.704) | -87.3% | 5.14 | 206.49 | 0 |
| Git | B | source edit | 0.684 (0.670–0.721) | -86.9% | 16.57 | 206.49 | 243 |
| Git | B | header edit | 5.425 (5.329–5.676) | +3.7% | 19.16 | 206.49 | 66,189 |
| Redis | A | clean | 1.246 (1.232–1.289) | +0.0% | 22.67 | 0.00 | 0 |
| Redis | A | populate cache | 1.403 (1.378–1.433) | +12.6% | 25.07 | 53.59 | 0 |
| Redis | A | unchanged | 0.196 (0.190–0.201) | -84.3% | 10.80 | 53.60 | 0 |
| Redis | A | source edit | 0.221 (0.215–0.231) | -82.3% | 26.86 | 53.60 | 260 |
| Redis | A | header edit | 1.024 (1.013–1.157) | -17.8% | 27.11 | 53.62 | 6,027 |
| Redis | B | clean | 1.282 (1.227–1.476) | +0.0% | 22.68 | 0.00 | 0 |
| Redis | B | populate cache | 1.398 (1.378–1.594) | +9.0% | 25.07 | 53.59 | 0 |
| Redis | B | unchanged | 0.195 (0.190–0.203) | -84.8% | 10.80 | 53.60 | 0 |
| Redis | B | source edit | 0.221 (0.216–0.230) | -82.8% | 26.86 | 53.60 | 260 |
| Redis | B | header edit | 1.025 (1.004–1.066) | -20.0% | 27.11 | 53.62 | 6,027 |
| BusyBox | A | clean | 7.131 (7.033–7.278) | +0.0% | 32.22 | 0.00 | 0 |
| BusyBox | A | populate cache | 7.786 (7.729–8.185) | +9.2% | 38.45 | 154.39 | 0 |
| BusyBox | A | unchanged | 0.969 (0.953–1.011) | -86.4% | 6.75 | 154.40 | 0 |
| BusyBox | A | source edit | 1.023 (0.986–1.095) | -85.7% | 20.93 | 154.40 | 325 |
| BusyBox | A | header edit | 7.653 (7.425–7.903) | +7.3% | 38.42 | 154.40 | 17,872 |
| BusyBox | B | clean | 6.881 (6.790–6.942) | +0.0% | 32.22 | 0.00 | 0 |
| BusyBox | B | populate cache | 7.559 (7.475–7.607) | +9.9% | 38.46 | 154.39 | 0 |
| BusyBox | B | unchanged | 0.976 (0.958–0.990) | -85.8% | 6.75 | 154.40 | 0 |
| BusyBox | B | source edit | 0.997 (0.983–1.019) | -85.5% | 20.93 | 154.40 | 325 |
| BusyBox | B | header edit | 7.229 (7.146–7.372) | +5.1% | 38.42 | 154.40 | 17,872 |

Every goal and its result:

| Goal | Run A | Run B | Met |
|---|---:|---:|---|
| Git unchanged, at least 85% less | 87.5% | 87.3% | yes |
| Redis unchanged, at least 85% less | 84.3% | 84.8% | no |
| BusyBox unchanged, at least 85% less | 86.4% | 85.8% | yes |
| Git source edit, at least 80% less | 87.2% | 86.9% | yes |
| Redis source edit, at least 80% less | 82.3% | 82.8% | yes |
| BusyBox source edit, at least 80% less | 85.7% | 85.5% | yes |
| Git header edit, at most 5% more | 3.9% | 3.7% | yes |
| Redis header edit, at most 5% more | −17.8% | −20.0% | yes |
| BusyBox header edit, at most 5% more | 7.3% | 5.1% | no |
| Faster than tcc on three of five inputs | 2 | 3 | no |
| Faster than gcc and clang on all five | 5 | 5 | yes |

Separate reviews of the changes since v0.1.0 covered caches, expressions,
GNU C, diagnostics, the linker and the preprocessor. They reported 35
problems, and all but two were real as described. The
[changelog](CHANGELOG.md) lists the fixes under "Fixed". Independent
tests of those fixes found five regressions, which were fixed too. The
last two came after the timings above. Fixing them did not change the
times of SQLite, the generated program or stdio by more than 0.3%.

The complete test suite passes with stable Rust and 1.85. Objects of the
three projects are the same as before the fixes. 4,000 cached builds
after random edits matched clean ones, and 1,000 more random programs
matched gcc and clang. The fixes made stdio 1% slower and large files less than that.
`tools/compression.py` was not run because the zlib and bzip2 sources
were not on the machine.

#### Step 100 Release

Pushing the tag `v0.2.0` ran the
[release workflow](.github/workflows/release.yml). It ran the tests, built
the static compiler with `tools/release.sh` and published the archive and
its checksum on the
[release page](https://github.com/KaroqDave/CompilerKQ/releases/tag/v0.2.0).
It then downloaded both without a login, as the
[README](README.md#install-v020) describes, checked the checksum and
compiled and ran the supplied example on Debian 12 and 13, Ubuntu 22.04
and 24.04, Fedora and Arch Linux. All of them
[passed](https://github.com/KaroqDave/CompilerKQ/actions/runs/53153780978).

#### Step 17 benchmarks

The step 17 compiler at `4fbd5d1` used the same machine, compiler versions
and eight-round serial command as the [README](README.md#earlier-serial-benchmarks).
Each cell gives the median and range in milliseconds. This build beat
tcc on one input and took 15.9% longer on the generated program.

| Input | kqcc | gcc -O0 | clang -O0 | tcc |
|---|---:|---:|---:|---:|
| Return 42 | 0.374 (0.362–0.396) | 4.836 (4.802–5.230) | 6.096 (6.004–6.634) | 0.477 (0.462–0.503) |
| stdio | 1.488 (1.480–1.498) | 6.118 (6.100–6.130) | 7.113 (7.076–7.152) | 0.916 (0.910–0.927) |
| Generated 3,000 | 121.544 (121.029–122.042) | 5990.109 (5980.498–6004.281) | 1293.020 (1290.577–1295.807) | 104.914 (104.588–105.396) |
| Lua | 180.158 (180.011–180.275) | 765.082 (764.275–767.184) | 455.235 (453.690–455.648) | 71.995 (71.910–72.350) |
| SQLite | 112.429 (111.846–112.790) | 1879.041 (1873.754–1881.389) | 495.360 (492.190–496.575) | 52.042 (51.577–52.176) |

The extended run used logical CPUs 4–7 so that four workers could run
at once. Each cell gives the median and range in milliseconds after one
warm-up and five timed rounds.

```sh
taskset -c 4-7 tools/benchmark.py --extended --jobs 4 --runs 5 --lua-src lua-5.4.8/src
```

| Compiler | Version query | Nine files sharing headers | 1,024 macro calls | Lua |
|---|---:|---:|---:|---:|
| kqcc | 0.317 (0.299–0.388) | 18.693 (18.685–18.776) | 3.564 (3.533–3.577) | 181.438 (181.049–181.723) |
| gcc -O0 | 0.514 (0.453–0.662) | 58.535 (57.564–58.867) | 18.679 (18.170–19.074) | 778.542 (771.052–781.753) |
| clang -O0 | 5.876 (5.675–6.224) | 70.290 (69.122–73.440) | 12.451 (12.332–12.619) | 472.537 (471.839–479.676) |
| tcc | 0.302 (0.294–0.328) | 12.924 (12.150–13.247) | 1.458 (1.417–1.511) | 72.175 (70.974–72.644) |
| kqcc `-j1` | — | 9.968 (9.719–10.391) | — | 114.137 (113.643–114.585) |
| kqcc `-j4` | — | 4.722 (4.679–4.910) | — | 40.009 (39.747–40.779) |

The first four rows use one process per source. The last two pass all
sources to one kqcc process, allowing it to share scanned headers. Even
with one worker, that cut median build time by 47% for the nine files
and 37% for Lua. Only the serial run on CPU 4 counts towards the roadmap
goal.

#### Step 17 profiles

Parsing dominated the generated file. Preprocessing took the most time
on stdio, Lua and SQLite. For Lua alone, scanning and tokenising lines
took 47.401 ms, more than twice the time spent parsing.

| Input | Preprocessing (ms) | Parsing (ms) | Machine code (ms) | Allocations |
|---|---:|---:|---:|---:|
| Return 42 | 0.001 | 0.007 | <0.001 | 31 |
| stdio | 1.157 | 0.072 | 0.002 | 3,186 |
| Generated 3,000 | 2.761 | 100.011 | 16.420 | 11,481 |
| Lua | 156.210 | 23.246 | 1.509 | 712,883 |
| SQLite | 72.396 | 40.726 | 5.642 | 238,195 |
| Nine files sharing headers | 16.586 | 1.036 | 0.010 | 49,616 |
| 1,024 macro calls | 2.126 | 1.064 | 0.074 | 17,578 |

These are separate `--stats -c` measurements on CPU 4 with the same
sources and flags, one process per file. Sum each stage across the files
in a build, discard one warm-up and take the median of five builds.
Parsing includes on-demand lexing. Preprocessing includes header reads.
The table omits the initial source read, object generation and output write.

To locate work within each stage, run the following five times per input
and take the median share of user CPU time for each function. For SQLite
use `sqlite-amalgamation-3500400/sqlite3.c` alone.

```sh
tools/random_programs.py --emit 1 --functions 3000 > target/generated.c
src=target/generated.c
taskset -c 4 perf record -o target/kqcc.perf -e cpu-clock:u -F 9999 -- \
    target/release/kqcc -c "$src" -o target/profile.o
perf report -i target/kqcc.perf --stdio --no-children
```

On the generated input, `Lexer::read` accounted for 20.2% of samples,
`Parser::binary` 7.7% and `Parser::primary` 7.7%. On the SQLite engine,
`tokenize_into` led at 11.8% and `Lexer::read` accounted for 3.7%.

On direct source input, `Lexer::peek` scans a token and restores the byte
position, so consuming it scans it again.
On the generated file, `--stats -c` counted 3,307,091 scans against
2,787,136 tokens with `--stats -E`. Temporary counters confirmed 519,955
lookahead scans, including 486,584 from the step 17 parser checking
whether a type follows `(` in `Parser::parenthesized_type`.

#### Faster parsing

Step 18 consumes the opening parenthesis before checking for a type.
This lets casts and grouped expressions share the next token, including
inside `sizeof`. On the generated file, scans fell to 2,820,507.
In an initial trial on this file, caching one token in the lexer took
117.5 ms (median of eight runs). Consuming the parenthesis first took
115.4 ms (median of six runs) and avoided a cache check on every token.

The parser also tries ordinary decimal `int` constants first and checks
integer suffixes without allocating a lowercase copy. Binary operators
skip conversions for matching integer types that need no promotion.
Bit-fields still go through the full conversion rules.

Nested declarators share two buffers for their parts and parameter
types. A sorted index lets the parser find a function type by binary
search on its return type, variadic flag and parameter types. When a
system declaration is rejected, the parser discards its unfinished
declarators and removes any new signatures from the index.

| Serial build | Step 17 (ms) | Step 18 (ms) |
|---|---:|---:|
| Return 42 | 0.432 | 0.434 |
| stdio | 1.874 | 1.852 |
| Generated 3,000 | 120.647 | 101.544 |
| Lua | 181.151 | 179.863 |
| SQLite | 112.217 | 107.493 |

These are median times for release builds of `4fbd5d1` and step 18
on logical CPU 4 of the [README machine](README.md#earlier-serial-benchmarks).
Use the five serial benchmark inputs and flags, one `-c` process per
source with incremental caching off. After one warm-up, alternate the
starting compiler for 12 rounds with `benchmark.py`'s `sample` and
`measure`. The final objects matched byte for byte on all five inputs.
Build time fell by 15.8% on the generated file, 0.7% on Lua and 4.2%
on SQLite.

Separate `--stats -c` runs show where the savings came from. These are
medians of five builds after one warm-up, summing across source files as
in the [step 17 profiles](#step-17-profiles). Parsing includes on-demand
lexing. Allocation counts exclude reallocations.

| Input | Step 17 parsing (ms) | Step 18 parsing (ms) | Step 17 allocations | Step 18 allocations |
|---|---:|---:|---:|---:|
| Return 42 | 0.009 | 0.008 | 31 | 32 |
| stdio | 0.073 | 0.071 | 3,186 | 2,737 |
| Generated 3,000 | 100.071 | 81.395 | 11,481 | 5,716 |
| Lua | 23.368 | 21.771 | 712,883 | 644,784 |
| SQLite | 41.010 | 36.554 | 238,195 | 200,712 |

The step 18 results below come from a separate eight-round comparison
with all four compilers on CPU 4.
Each cell gives the median and range in milliseconds.

| Input | kqcc | gcc -O0 | clang -O0 | tcc |
|---|---:|---:|---:|---:|
| Return 42 | 0.382 (0.375–0.406) | 4.829 (4.810–5.100) | 6.081 (6.020–6.461) | 0.477 (0.451–0.494) |
| stdio | 1.489 (1.479–1.496) | 6.121 (6.094–6.159) | 7.133 (7.098–7.187) | 0.921 (0.916–0.924) |
| Generated 3,000 | 102.776 (102.291–102.892) | 5988.383 (5974.742–5995.871) | 1295.879 (1292.290–1298.551) | 105.360 (104.507–105.754) |
| Lua | 180.016 (179.827–180.153) | 765.602 (764.379–766.629) | 455.540 (453.541–457.404) | 72.048 (71.981–72.118) |
| SQLite | 108.335 (108.113–108.960) | 1878.964 (1875.770–1883.076) | 495.318 (492.281–495.903) | 52.008 (51.652–52.246) |

#### Preprocessor measurements

Step 9 used the command above on the [README benchmark machine](README.md#earlier-serial-benchmarks).
Each row adds changes to the previous build. Times are medians in milliseconds
for fresh serial builds, including process startup. All four compilers ran in
each round.

| kqcc build | Return 42 | stdio | Generated 3,000 | Lua | SQLite |
|------------|----------:|------:|----------------:|----:|-------:|
| Baseline (`d951bca`) | 0.355 | 2.082 | 120.035 | 285.874 | 188.805 |
| Header guards | 0.354 | 1.976 | 121.852 | 275.910 | 201.376 |
| Inline spellings and line buffers | 0.360 | 1.583 | 121.199 | 221.705 | 152.269 |
| Direct parser input and buffer reuse | 0.354 | 1.513 | 122.285 | 193.062 | 133.997 |

The guard-only build took longer on SQLite. A separate eight-run comparison
of the completed compiler with guard detection enabled and disabled measured
132.8 ms and 136.9 ms respectively for SQLite.

The complete change reduced compilation time by 27% for stdio, 32% for Lua
and 29% for SQLite relative to the baseline. The experimental goals of
1.2 ms, 150 ms and 125 ms for those three workloads remain open.

#### Release tuning

The release profile uses ThinLTO and one code generation unit. These settings
optimise kqcc itself, not the C programs it compiles. The table shows median
milliseconds for the step 10 compiler on logical CPU 4 of the README machine.
Each case used one warm-up and 12 timed `-c` runs, rotating the starting
compiler. These are small comparisons, not replacements for the full benchmark.

| Release build | stdio | Four headers | Macros | Generated 70 |
|---|---:|---:|---:|---:|
| Cargo defaults | 1.581 | 2.264 | 3.305 | 3.245 |
| One unit | 1.588 | 2.279 | 3.313 | 3.307 |
| One unit, ThinLTO | 1.560 | 2.224 | 3.207 | 3.171 |
| One unit, fat LTO | 1.560 | 2.249 | 3.195 | 3.161 |
| One unit, native CPU | 1.562 | 2.241 | 3.308 | 3.268 |
| One unit, PGO | 1.538 | 2.178 | 3.003 | 2.653 |

The inputs were `tests/run/stdio.c`, `part0.c` and `macros.c` from
`tools/benchmark.py`'s `frontend_inputs`, and seed 1 from
`tools/random_programs.py --emit 1 --functions 70`. Fat LTO took longer to
build without a consistent advantage over ThinLTO. Native CPU tuning ties
the binary to a particular processor. Profile-guided optimisation (PGO)
needs a separate training build. To try the PGO row with `llvm-profdata`
matching rustc's LLVM version, use a fresh profile directory:

```sh
work=$(mktemp -d)
(
    export CARGO_PROFILE_RELEASE_LTO=false
    export CARGO_TARGET_DIR="$work/build"
    RUSTFLAGS="-Cprofile-generate=$work/data" cargo build --release
    tools/random_programs.py --emit 7 --functions 70 > "$work/train.c"
    for src in tests/run/{stdio_streams,header_records,c11_headers,header_callback,header_setjmp,pp_header_macros}.c "$work/train.c"; do
        "$work/build/release/kqcc" -c "$src" -o "$work/train.o"
    done
    llvm-profdata merge -o "$work/merged.profdata" "$work/data"
    RUSTFLAGS="-Cprofile-use=$work/merged.profdata" cargo build --release
)
tools/benchmark.py --kqcc "$work/build/release/kqcc" --extended
```

A trial parsing a contiguous block of system declarations once still needed
the individual checks on the measured headers. We kept the checks. With
the same ThinLTO settings, `--stats` reported 4,328 → 3,884 allocations
for stdio and 7,653 → 6,804 for the four-header input after step 11.

#### Identifier lookup

Step 12 compared the step 11 release build with the same build using a
scoped index for typedefs and enumerators and numeric IDs for macros
disabled during expansion. Each replacement shares a set of disabled
macros. The first three IDs fit alongside the reference count. On the
macro input, `--stats` reported 16,543 allocations, down from 19,615.

| Serial build | Step 11 (ms) | Step 12 (ms) |
|--------------|-------------:|-------------:|
| stdio | 1.459 | 1.452 |
| Four headers | 2.108 | 2.086 |
| Macros | 3.093 | 2.963 |
| Generated 70 | 3.103 | 3.028 |
| Lua 5.4.8 | 184.616 | 176.217 |
| SQLite 3.50.4 | 130.091 | 109.758 |

These are median times on logical CPU 4 of the README machine. The first
four inputs are the [release tuning](#release-tuning) cases, with 24 timed
rounds each. Lua and SQLite used the [real program](CONTRIBUTING.md#real-programs) sources
and flags with 12 rounds each. Both compilers ran once to warm up, then
alternated starting order using `benchmark.py`'s `sample` and `measure`.
Each source had its own `-c` invocation. The last round's objects matched
byte for byte across the two builds.

Three trials helped narrow the change. Reducing the inline spelling limit
from 22 to 14 bytes shrank preprocessing tokens from 40 to 32 bytes but
raised allocations for `sqlite3.c` from 187,071 to 238,516. Caching IDs
for names in macro bodies slowed the macro input. Interning local variable
names also slowed the generated input. We kept the original token layout
and the linear search through a function's locals.

#### Streaming preprocessing

In step 13 the parser pulls batches of up to 256 ordinary C tokens.
The preprocessor can pause in a replacement list and resume on the next
request. A system declaration stays together until the parser can check
it. Consumed token records are reused. The original source, spelling
bytes and source locations remain available for names and diagnostics.
A logical line or a macro argument can still be larger than a batch.

| Input | Step 12 (ms) | Step 13 (ms) | Step 12 peak RSS (KiB) | Step 13 peak RSS (KiB) |
|-------|-------------:|-------------:|-----------------------:|-----------------------:|
| stdio | 1.527 | 1.612 | 3,696 | 3,620 |
| Macros | 3.102 | 3.703 | 5,068 | 4,304 |
| Array with 100,000 macro calls | 51.929 | 71.191 | 75,152 | 35,696 |
| SQLite 3.50.4 engine | 84.951 | 91.526 | 39,400 | 28,760 |

These are medians for `-c` on logical CPU 4 of the README machine,
comparing release builds from `6f4fa1a` and step 13. After one warm-up,
the two builds alternated starting order for 12 timed rounds. Peak RSS
uses five separate runs with `--stats`. All four objects matched byte for
byte. The first two inputs are from [release tuning](#release-tuning).
The SQLite input is `sqlite3.c` alone.

To reproduce the array input, put `#define F(x) ((x) + 1)` on the first
line, then `int a[] = {`, then 100,000 lines of `F(41),` and finally `};`.
With `int main(void) { return missing; }` added before the first line,
both compilers reported the undeclared name. Time to reject the file fell
from 28.946 ms to 0.515 ms. Successful builds used less memory but took
longer, particularly when each macro call produced only a few tokens.

#### Shared header scanning

Step 14 shares unexpanded header tokens when an invocation has at least
two C inputs. Workers read each header path once and scan it on demand
in 4 KiB pages, finishing the last logical line of each page. Each inclusion
evaluates conditionals, expands macros and applies line directives locally.
A lexical error in a skipped branch stays silent. This in-memory cache
lasts for one invocation. [Step 20](#persistent-header-cache) also saves
system headers on disk for incremental builds.

| Input | Jobs | Step 13 (ms) | Step 14 (ms) | Step 13 peak RSS (KiB) | Step 14 peak RSS (KiB) |
|-------|-----:|-------------:|-------------:|-----------------------:|-----------------------:|
| Nine files sharing four headers | 1 | 15.685 | 10.387 | 3,688 | 5,212 |
| Nine files sharing four headers | 4 | 5.626 | 4.883 | 5,904 | 6,188 |
| Lua 5.4.8, 34 files | 1 | 162.689 | 116.576 | 7,396 | 11,348 |
| Lua 5.4.8, 34 files | 4 | 53.135 | 40.346 | 14,716 | 16,580 |

These are medians on logical CPUs 4–7 of the README machine. Each build
used one `kqcc -c` invocation with the [extended benchmark](CONTRIBUTING.md#compilation-benchmarks)
inputs and flags. After one warm-up, the two release builds alternated
starting order for 12 timed rounds using `benchmark.py`'s `sample` and
`measure`. Peak RSS uses five separate runs with `--stats`. The final
objects matched byte for byte.

Retaining tokens raised peak memory. On the nine-file input, header
reads fell from 423 to 34 and tokens scanned from 122,525 to 25,545.
For Lua, reads fell from 3,504 to 148 and tokens scanned from 1,227,227
to 208,252.

#### Lexical scanning

Step 15 compared the step 14 scanner with two ways of searching several
bytes at once. Both check for preprocessing triggers, find line endings
and slashes in one pass, and search for the end of a block comment.
The word version compares eight bytes in a `u64`. It XORs the word with
eight copies of the target byte and marks each zero byte in its high bit.
The SSE2 version compares 16 bytes and extracts one bit per match.
Both finish short tails byte by byte.

| Serial build | Step 14 (ms) | 64-bit words (ms) | SSE2 (ms) |
|---|---:|---:|---:|
| stdio | 1.556 | 1.469 | 1.426 |
| Four headers | 2.264 | 2.101 | 2.032 |
| Macros | 3.687 | 3.526 | 3.515 |
| 100,000 comment lines with preprocessing | 13.154 | 10.812 | 9.716 |
| 50,000 declarations with comments | 8.730 | 7.262 | 6.724 |
| Generated 3,000 | 125.047 | 122.508 | 120.811 |
| Lua 5.4.8, 34 files | 191.687 | 180.150 | 175.886 |
| SQLite 3.50.4 engine | 91.279 | 86.029 | 83.903 |

These are median times on logical CPU 4 of the README machine. Each
release build ran once to warm up, then `benchmark.py`'s `sample` and
`measure` rotated the starting compiler over 15 rounds, with a separate
`-c` invocation per source. The final objects matched byte for byte.
We kept SSE2, which is available on every x86-64 CPU. It cut build time
by about 8% for both Lua and SQLite relative to step 14.

The first three inputs are from [release tuning](#release-tuning).
For the comment lines, start with `#define X 42`, repeat a line containing
`/*`, 72 copies of `c` and `*/`, then finish with
`int main(void) { return X; }`. For the declarations, start with a block
comment containing 78 copies of `a`, then repeat `int /*...*/ f(void);`
with 60 copies of `b` in the comment. End each line with LF.
The remaining inputs use the [benchmark](CONTRIBUTING.md#compilation-benchmarks) sources
and flags, with only `sqlite3.c` for SQLite.

#### Incremental compilation

In step 16, `--incremental <dir>` stores each source's functions by name.
The cache compares the full encoding of the resolved tree, including
parameter locations, frame layout, widths, operations and constants.
This keeps a change to a macro, record layout or calling convention
visible even if the function's source text stays the same.

Function IDs and data offsets can move between builds. Each cached call
or address records its offset within the function and the index of the
expression that supplied the target. On reuse, the generator takes the
target from the current tree. The usual ELF and object writers handle
the resulting references. Static data is built afresh.

A successful compilation saves a snapshot with a checksum. Small edits
go in a separate file tied to that snapshot. Once the updates reach half
the snapshot size, kqcc writes a new snapshot. Replacing the compiler
or failing a checksum makes old entries unavailable. Use `--stats` to
see how many of the functions emitted were reused. The function cache
timer includes validation, replay and cache I/O.

| Serial build | No cache (ms) | Empty cache (ms) | Unchanged (ms) | One edit (ms) |
|---|---:|---:|---:|---:|
| Generated 3,000 | 122.579 | 137.511 | 119.969 | 119.918 |
| SQLite 3.50.4 engine | 84.498 | 89.114 | 83.757 | 84.037 |

These are median times for a release build on logical CPU 4 of the
[README machine](README.md#earlier-serial-benchmarks). Each case had one
warm-up and 15 timed `-c` invocations, rotating the starting case each
round. Use the generated benchmark file and `sqlite3.c` alone. Give
the empty-cache case a fresh directory every time. For the edit case,
append `int kqcc_check(void) { return 0; }` and increment the constant
each round. Every object matched a build without caching byte for byte.

The edit reused 3,001 functions in the generated file and 2,548 in
SQLite. The time savings were small because preprocessing and parsing
still dominate. Holding the snapshot also raised peak RSS. In separate
`--stats` runs on unchanged files with the extra function, the generated
input went from 26,432 to 45,564 KiB and SQLite from 28,740 to 35,616 KiB.

#### Incremental parsing

Step 19 adds an earlier check to the [function cache](#incremental-compilation).
The parser reads each function declaration through its opening brace.
The cache compares the declarations so far, including this one, against
the saved snapshot and any update. Each file stores the declaration
sequence once, with a length per function. A mismatch rules out skipping
later bodies from that snapshot. An edit confined to an ordinary function
body leaves later declarations unchanged.

On direct input, the comparison uses exact source bytes. Even a change
to a comment can cause a miss. With preprocessing, the comparison uses
expanded tokens, including boundaries and spellings. Directives still run
in order. If a body differs partway through, the parser reads the tokens
already compared before asking the preprocessor for more. This keeps
source locations and avoids repeating warnings.

Matching declarations preserve function IDs, symbol indices and static
data offsets. A skipped body restores its calls, address references and
the set of functions it used, including references needed for undefined
static function diagnostics. Bodies that add static storage, define records
or declare external symbols are parsed again and included in the history
checked for later functions. Deferred inline definitions are parsed too.
After a miss, the resolved tree can still qualify for machine code reuse.

| Serial build | No cache (ms) | Empty cache (ms) | Unchanged (ms) | One edit (ms) |
|---|---:|---:|---:|---:|
| Generated 3,000, step 18 | 102.228 | 116.820 | 99.626 | 99.290 |
| Generated 3,000, step 19 | 99.895 | 117.324 | 13.569 | 13.066 |
| SQLite engine, step 18 | 81.795 | 86.389 | 81.344 | 81.446 |
| SQLite engine, step 19 | 82.330 | 90.195 | 72.487 | 73.805 |

These are medians using the [step 16 procedure](#incremental-compilation)
on CPU 4, rotating the eight cases for each input over 12 timed rounds.
The final objects matched clean builds byte for byte. Unchanged builds
skipped all 3,001 bodies on the generated file and 2,150 of 2,548 on
`sqlite3.c`. Preprocessing still runs on SQLite.

Saving the extra inputs took more time on an empty cache and more
memory on a warm build. In five separate `--stats` runs on unchanged
inputs, median peak RSS rose from 45,260 to 52,908 KiB for the generated
file and from 35,632 to 41,000 KiB for SQLite.

#### Persistent header cache

Step 20 saves logical lines from the [shared scanner](#shared-header-scanning)
for installed headers. A path hash selects a file in the `--incremental`
directory. Reuse requires an exact match of the compiler
identity and header bytes, plus a valid checksum. This catches edits
even when file size and modification time stay the same. Include lookup
still runs for every directive, so a new `-I` directory can override an
installed header.

Each line records the next physical line number, directive kind and
unexpanded tokens with spacing and source positions. A reader can skip
a whole line or unpack just the directive prefix in an inactive group.
An unterminated literal is reported only if the reader selects that part
of the line. Each translation unit applies its own macro definitions,
include guards and `#line` mappings. Workers share the same saved bytes.
After successful compilation, kqcc writes new entries atomically using
the same input checks as the function cache.

| Serial build | Step 20, no cache (ms) | Step 19, warm (ms) | Step 20, empty (ms) | Step 20, warm (ms) |
|---|---:|---:|---:|---:|
| stdio | 1.899 | 1.912 | 2.939 | 1.821 |
| Four headers | 2.148 | 2.171 | 3.333 | 2.007 |
| Nine files sharing four headers | 19.162 | 19.435 | 19.422 | 18.008 |
| Lua 5.4.8, 34 files | 181.042 | 178.361 | 180.243 | 169.287 |

These are medians for release builds of `011a2c0` and step 20 on logical
CPU 4 of the [README machine](README.md#earlier-serial-benchmarks). Use
[stdio.c](tests/run/stdio.c), `part0.c` and all nine header inputs from
`benchmark.py`'s `frontend_inputs`, and the usual Lua sources and flags.
Run one `-c` process per file. Give each incremental case its own cache
directory shared by all files in that build. The cache and objects were
on tmpfs under `/tmp`. Clear the empty case before each build. Use
`benchmark.py`'s `sample` and `measure` with one warm-up and 16 timed
rounds, rotating the starting case. The final objects matched
byte for byte across all four cases.

Warm incremental builds took 5–8% less time than in step 19. Populating
the cache cost more on a single file. In a serial multi-file build, later
processes could already reuse headers from the first file. In separate
`--stats` runs, stdio reused 25 system headers and scanned 84 tokens,
down from 8,043. The four-header input reused 34 headers and scanned 43
tokens, down from 13,605. Median peak RSS over five warm runs rose from
3,796 to 4,220 KiB for stdio and from 3,972 to 4,564 KiB for four headers.

#### Code generation fast paths

On the generated file, step 20 spent 5.5% of user CPU samples in
`Codegen::expr` and 2.5% in `Codegen::load_simple`. These are shares of
the whole compile, using the [step 17 profiler](#step-17-profiles) over
15 serial builds in one recording. The generated object alone contained
153,224 loads of the constant 1024 into `ecx`, mostly for remainders.

Step 21 keeps a right-hand `int` literal while emitting the left operand,
so the generator can load the literal without inspecting the node again.
Inlining simple loads and memory encodings lets Rust specialise them for
known registers and opcodes. Appending instruction bytes together saves
capacity checks. Patching jumps now leaves the buffer available to the
next function.

| Input | Step 20 build (ms) | Step 21 build (ms) | Step 20 machine code (ms) | Step 21 machine code (ms) |
|---|---:|---:|---:|---:|
| Return 42 | 0.353 | 0.352 | <0.001 | <0.001 |
| stdio | 1.493 | 1.491 | 0.002 | 0.002 |
| Generated 3,000 | 100.271 | 97.409 | 16.108 | 14.329 |
| Lua | 180.437 | 180.048 | 1.494 | 1.411 |
| SQLite | 107.916 | 107.891 | 5.534 | 5.129 |

These are medians for release builds on logical CPU 4 of the
[README machine](README.md#earlier-serial-benchmarks). Use the five serial
benchmark inputs and flags with one `-c` process per file and caching off.
Use `benchmark.py`'s `sample` and `measure` with one warm-up and 12 timed
rounds, alternating which compiler runs first. Repeat separately with
`--stats`, summing machine code time across files before taking the median.

Machine code generation took 11% less time on the generated file, 5.6%
less on Lua and 7.3% less on SQLite. The full generated build took 2.9%
less time. The other build times changed by less than 1%. All five
builds produced byte-for-byte identical objects across the two versions.
The generated program, Lua and SQLite also passed the gcc comparisons.

#### Step 28 benchmarks

The [eight-round serial run](CONTRIBUTING.md#compilation-benchmarks) used the release
build of `be67b79` on logical CPU 4 of the [README machine](README.md#earlier-serial-benchmarks).
Each cell gives the median and range in milliseconds. All five programs
passed the output checks, including reading Lua bytecode and SQLite
databases across all four builds.

| Input | kqcc | gcc -O0 | clang -O0 | tcc |
|---|---:|---:|---:|---:|
| Return 42 | 0.369 (0.363–0.391) | 4.795 (4.785–4.992) | 6.053 (6.008–6.436) | 0.472 (0.453–0.480) |
| stdio | 1.509 (1.496–1.524) | 6.102 (6.073–6.121) | 7.120 (7.089–7.149) | 0.916 (0.903–0.929) |
| Generated 3,000 | 101.529 (101.105–102.167) | 5989.130 (5985.035–6014.679) | 1297.109 (1291.377–1304.730) | 105.012 (104.499–105.730) |
| Lua | 181.118 (180.980–181.265) | 765.263 (764.308–768.101) | 455.335 (453.664–456.784) | 72.045 (71.995–72.115) |
| SQLite | 109.398 (108.856–109.729) | 1877.251 (1872.846–1883.323) | 495.203 (493.283–497.204) | 52.005 (51.705–52.341) |

#### Step 28 profiles

The closest loss to tcc was on [stdio](tests/run/stdio.c). To match
tcc, kqcc would need to cut its median time by 39.3% on stdio, 52.5%
on SQLite or 60.2% on Lua. Preprocessing dominated all three builds.

| Input | Preprocessing (ms) | Scanning and tokenisation within preprocessing (ms) | Parsing (ms) | Machine code (ms) |
|---|---:|---:|---:|---:|
| Return 42 | <0.001 | — | 0.008 | <0.001 |
| stdio | 1.168 | 0.387 | 0.075 | 0.002 |
| Generated 3,000 | 2.798 | — | 80.948 | 14.361 |
| Lua | 157.827 | 48.267 | 22.697 | 1.387 |
| SQLite | 72.701 | 29.968 | 37.899 | 5.169 |

These are separate [`--stats -c` runs](#profiling-kqcc) on CPU 4 with
the same inputs and flags. Sum each stage across the files in a build,
discard one warm-up and take the median of seven builds. Parsing includes
on-demand lexing for files that bypass the preprocessor. The timers add
overhead, so use the uninstrumented run above for compiler comparisons.

The 300-byte stdio source led kqcc to read 32 headers totalling 159,695
bytes. It scanned 8,125 tokens and expanded 469 macros. Line scanning
and tokenisation took a third of preprocessing time, the largest
individually timed part.

| Work within stdio preprocessing | Median (ms) |
|---|---:|
| Line scanning and tokenisation | 0.387 |
| Header reads | 0.099 |
| System declaration checks | 0.099 |
| Header lookup | 0.088 |
| Macro expansion | 0.051 |
| Other work, including directives and preparing parser input | 0.438 |

The last row is the median time left after subtracting the five timers
from preprocessing in each run. Medians need not add up to the total.

Without `--stats`, the two functions with the most user-space cycle
samples were [`tokenize_into` and `Lines::read`](src/preprocess/tokens.rs)
at 13.7% and 8.1% of the whole compile. `Preprocessor::fill` accounted
for 6.3% and `core::str::converts::from_utf8` for 6.2%. Step 29 starts
with scanning and tokenisation. The 0.593 ms gap exceeds even the
instrumented time for that work alone.

For enough samples on this short input, record 500 separate compilations
at a time. Repeat five times and take the median share for each symbol.
The report filters out the shell and counts samples in each function
without its callees.

```sh
taskset -c 4 perf record -o target/stdio.perf -e cycles:u -c 100003 -- sh -ec '
    for i in $(seq 500); do
        target/release/kqcc -c tests/run/stdio.c -o target/stdio.o
    done'
perf report -i target/stdio.perf --stdio --no-children --comms=kqcc \
    --percentage relative --sort dso,symbol
```

#### Faster clean builds

Step 29 reduced clean build time by 7.9% on stdio, 7.2% on Lua and
3.9% on SQLite. The other two medians changed by less than 0.3%.
The [step 28 profile](#step-28-profiles) pointed to line scanning and
tokenisation. On stdio their combined time fell from 0.387 to 0.299 ms.

The scanner uses a byte table for identifiers and skips the directive
name check on ordinary lines. It stops filling trailing block comments
with spaces once there are no more columns to preserve. When reading
an unshared file, it skips empty and inactive lines in one request.
The preprocessor checks token kinds and spelling bytes directly in
common directive tests. It can pass ordinary system header tokens to
the declaration filter without setting up a macro expansion for each.

| Input | Step 28 build | Step 29 build | Step 28 preprocessing | Step 29 preprocessing | Step 28 scanning | Step 29 scanning |
|---|---:|---:|---:|---:|---:|---:|
| Return 42 | 0.373 | 0.374 | 0.001 | <0.001 | — | — |
| stdio | 1.530 | 1.409 | 1.176 | 0.976 | 0.387 | 0.299 |
| Generated 3,000 | 99.534 | 99.402 | 2.813 | 2.754 | — | — |
| Lua | 181.964 | 168.835 | 157.847 | 137.345 | 48.465 | 37.718 |
| SQLite | 109.066 | 104.837 | 72.822 | 64.261 | 30.093 | 24.784 |

All times are medians in milliseconds. Compare the release build of
`be67b79` with step 29 on CPU 4 using the [serial inputs and flags](CONTRIBUTING.md#compilation-benchmarks).
Use `benchmark.py`'s `sample` and `measure` with one warm-up and 12 timed
rounds, alternating which compiler runs first. The final objects matched
byte for byte on all five inputs.

Repeat separately with `--stats`, summing each stage across the files
before taking the median. Scanning includes tokenisation and counts
towards preprocessing. The two inputs with dashes use the lexer directly.
The token counts matched on every input. Skipping empty lines in one
request also reduces timer overhead, so the build columns use runs
without `--stats`.

The step 29 results come from a separate eight-round run with all four
compilers. Each cell gives the median and range in milliseconds.
All five program checks passed, including the Lua bytecode and SQLite
database comparisons. kqcc still beat tcc on two inputs. The closest
loss was stdio at 1.387 ms against 0.919 ms.

| Input | kqcc | gcc -O0 | clang -O0 | tcc |
|---|---:|---:|---:|---:|
| Return 42 | 0.383 (0.372–0.416) | 4.838 (4.806–5.053) | 6.117 (6.023–6.568) | 0.480 (0.464–0.509) |
| stdio | 1.387 (1.378–1.396) | 6.118 (6.089–6.161) | 7.124 (7.118–7.180) | 0.919 (0.914–0.923) |
| Generated 3,000 | 100.967 (100.320–101.311) | 6009.186 (5987.393–6027.430) | 1298.183 (1291.134–1305.753) | 104.824 (104.462–105.527) |
| Lua | 167.720 (167.441–168.021) | 765.109 (764.618–765.678) | 455.436 (453.246–456.426) | 71.993 (71.830–72.304) |
| SQLite | 105.514 (104.936–105.727) | 1883.031 (1878.560–1885.730) | 495.839 (493.686–497.389) | 51.995 (51.705–52.504) |
