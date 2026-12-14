# To do

The roadmap tracks work in progress. The review checklist records problems
found in earlier versions and the tests that cover them.

## Roadmap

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
      benchmarks](README.md#compilation-benchmarks) against gcc, clang and tcc.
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
- [ ] **32. BusyBox applets.** Compile the implementations of `test` and
      `sort` with kqcc. Require those objects in the mixed build and
      compare exit status and output on successful and failing commands.
- [ ] **33. Redis atomics.** Implement the integer atomic operations and
      memory orders used by `atomicvar.h`. Test with multiple threads
      and reject unsupported atomic types and operations.
- [ ] **34. Extended precision.** Support x86-64 `long double` arithmetic,
      conversions and the System V ABI. Check fixed and variadic calls
      with gcc in both directions and retry the files blocked by `util.h`.
- [ ] **35. Linux interfaces for Redis.** Handle `__builtin_clzl` in
      `dict.c` and the statement expression in `CPU_SET`. Verify the
      packed layout of `struct epoll_event` against gcc and test event
      delivery through `epoll_wait`.
- [ ] **36. Redis server tests.** Require kqcc to compile the server,
      dictionary and event loop. Compare commands and database reloads
      with the gcc build over a private Unix socket. Report any remaining
      gcc objects and why they are needed.

Not planned: optimisation, other operating systems or processors, and C++.

This is a copy of the [roadmap in the README](README.md#roadmap). Tick a step
in both places when it is finished.

## Next up — step 32

In the [step 31 BusyBox build](CONTRIBUTING.md#git-redis-and-busybox),
all 566 rejected sources stopped at `ALIGN1` on `bb_uuenc_tbl_base64`
in `include/libbb.h`. gcc still supplies both applet implementations.

- [ ] Compile `coreutils/test.o` and `coreutils/sort.o` with kqcc and
      require both objects in the mixed build.
- [ ] Compare exit status and output with gcc for successful and failing commands.
- [ ] Rebuild BusyBox, group the first error per rejected source
      and record which objects the smoke tests exercise.

## Review findings

All nine findings from the review of `348c76f` are fixed. The examples below
describe the original behaviour and proposed fixes. The regression programs
are in `tests/run` and `tests/errors`. The mixed-object inline test is in
`tests/suite.rs`.

### Wrong code

These compile without an error and behave differently from gcc.

- [x] **A bit-field read through `=`, `op=`, `++`, `--` or the comma operator
      has the wrong value.** `src/parser/expressions.rs:729`

  `ParsedExpr::bitfield()` only recognises a direct `Deref(_, Bits)` node, so
  the result of `Assign`, `AssignOp`, `Increment` and `Comma` is treated as the
  declared type while the code generator leaves the 32-bit field
  representation in `rax`.

  ```c
  struct S { long lb:20; } s;
  long a = (s.lb = -5);           /* kqcc: 4294967291, gcc: -5 */
  ```

  The same happens with `(0, s.lb)`, `s.lb--` and `s.lb += 1`. With
  `unsigned b:3`, `((s.b = 0) - 1) > 0` is true with kqcc and false with gcc.

  Fix: carry the bit-field on `ParsedExpr` instead of deriving it from the node
  kind, and pass it through those four node kinds so that `cast()` and
  `promoted()` see it.

- [x] **A cast of a bit-field to its own declared type is ignored for integer
      promotion.** `src/parser/expressions.rs:88`

  `cast()` returns the same node when the widths match, so `bitfield()` and
  `promoted()` still see the `Deref(_, Bits)` node and promote the result of
  the cast to `int`.

  ```c
  struct S { unsigned b:3; unsigned one:1; } s = {0, 1};
  (unsigned)s.b - 1 > 0                   /* kqcc: false, gcc: true */
  (long)((unsigned)s.one << 31) > 0       /* kqcc: false, gcc: true */
  sizeof((int)s.b)                        /* kqcc: "sizeof applied to a bit-field" */
  ```

  Fix: when the operand is a bit-field, emit a real node or clear the
  bit-field flag on `ParsedExpr`, so the result has the type of the cast. This
  shares its groundwork with the entry above.

- [x] **`#pragma pack` is silently ignored.** `src/preprocess.rs:499`, and
      `_Pragma` at `src/preprocess.rs:342`

  The `"pragma" => {}` arm discards every pragma except `once`, so a packed
  struct gets a different layout than with gcc. This breaks the rule that
  unsupported input is an error.

  ```c
  #pragma pack(push, 1)
  struct H { char a; int b; short c; };
  #pragma pack(pop)
  /* kqcc: sizeof 12, b at offset 4.  gcc: sizeof 7, b at offset 1. */
  ```

  Fix: report an error for `#pragma pack` and other pragmas that change the
  layout, until packing is implemented.

- [x] **Arithmetic on a value of enum type differs from gcc.**
      `src/parser/specifiers.rs:241`

  `parse_enum` always returns `Ty::INT`. gcc and clang on x86-64 make an enum
  with no negative enumerator compatible with `unsigned int`.

  ```c
  enum E { A, B };
  enum E e = A;
  return e - 1 < 0;               /* kqcc: 1, gcc: 0 */
  ```

  `for (e = B; e >= A; e--)` ends with kqcc and does not end with gcc.

  Fix: record whether any enumerator is negative and give the enum type `UINT`
  otherwise, while the enumerator constants stay `int`. If `int` is intended,
  document the difference instead.

### Valid C that is rejected

- [x] **`NULL` cannot be used with a function pointer, and `cond ? p : NULL`
      has type `void *`.** `src/parser/expressions.rs:725`

  `is_null()` only accepts a zero of integer type, so `((void *)0)`, which is
  what `<stddef.h>` defines `NULL` as, is not a null pointer constant.
  `pointer_pair()` also leaves function pointers out of the conversion to
  `void *`.

  ```c
  int (*f)(int) = NULL;                   /* "incompatible types in conversion" */
  struct Cmd t[] = {{"a", NULL}};         /* the same */
  f != (void *)0                          /* "invalid operands for binary operator" */
  (c ? p : (void *)0)->v                  /* "incomplete object type" */
  ```

  Fix: treat an integer constant 0 cast to `void *` as a null pointer constant
  in `convert`, in the `==` and `!=` case of `operation`, and in
  `conditional`.

- [x] **A directive inside a skipped `#if` group is still fully tokenized.**
      `src/preprocess/tokens.rs:189`

  `Lines::next` only skips the lines that are not directives when the group is
  inactive. A line that starts with `#` goes through `tokenize`, which demands
  terminated character and string literals. The text of an active `#error` or
  `#warning` takes the same path.

  ```c
  #if 0
  #error This shouldn't happen    /* "2:20: error: unterminated character constant" */
  #endif
  ```

  `#warning Don't panic` in active code stops the compilation instead of
  warning.

  Fix: in an inactive group, lex only the name of the directive and the
  arguments of the conditionals. Treat the arguments of `#error`, `#warning`
  and `#pragma` as raw text.

- [x] **A tentative definition followed by the real definition is rejected as
      a redefinition.** `src/parser/declarations.rs:107`

  In `next_function`, an existing global that is not `extern` and is followed
  by `=` falls into the `Some(_) => redefinition` arm. C11 6.9.2 allows it.

  ```c
  int x;
  int x = 5;                      /* "2:5: error: redefinition of 'x'" */
  int main(void) { return x; }
  ```

  The same happens with `static int x; static int x = 5;`, which is the usual
  way to forward-declare a static table.

  Fix: let an initialised definition replace an earlier tentative
  (`DataRef::Zero`) one, and resolve the earlier references through a symbol
  index as is already done for `extern`.

- [x] **A large valid file fails with "macro expansion is too large".**
      `src/preprocess/macros.rs:146`

  The 64 MiB `MAX_WORK` budget is set once for each call of `expand()`, and
  `flush` passes all the text between two directives in one call. The budget
  therefore has to cover every macro use in a stretch without directives,
  instead of bounding one runaway expansion.

  ```c
  #define E(a, b, c) { a, b, c },
  /* a table of 150000 lines of E(i, i+1, i+2), no directive in between */
  ```

  This fails at about line 74477. 60000 lines compile, and gcc compiles the
  whole file.

  Fix: reset the budget for each top-level macro invocation, or scale it with
  the size of the input.

### Linking

- [x] **Two objects that include the same header with a plain `inline`
      function cannot be linked.** `src/parser/declarations.rs:50`

  The `inline` flag is parsed and only checked to require a function. The
  definition is then emitted as an ordinary strong global symbol. C11 6.7.4
  says an inline definition provides no external definition unless the unit
  also declares the function `extern`.

  ```c
  /* h.h */  inline int sq(int x) { return x * x; }
  /* a.c */  #include "h.h"
             extern inline int sq(int x);
  /* b.c */  #include "h.h"       /* and a call of sq */
  ```

  `kqcc -c a.c`, `kqcc -c b.c`, then `gcc -no-pie a.o b.o` fails with
  "multiple definition of `sq`". The same files built with gcc link and run.

  Fix: record `inline` on the function and emit an external symbol only when
  the unit has a declaration that is not inline or is `extern`. Otherwise make
  the symbol local or leave it out.
