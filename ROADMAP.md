# Roadmap

Open steps, in order. Steps 1–75 shipped in v0.1.0 and step 76 recorded
its baselines; see [completed steps](HISTORY.md#completed-steps).
[TODO.md](TODO.md#open-performance-goals) has the performance goals.

When a step is finished, move its entry to [HISTORY.md](HISTORY.md#steps-for-v020)
with a link to its results.

## v0.2.0

Make everyday C builds faster and easier to debug. Track how much work
it takes to run `make CC=kqcc -j8` on upstream projects and publish the
flags and source changes each one still needs.

### Faster incremental compilation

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

### Serial compilation speed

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

### Everyday development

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

### Reliability and release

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

## Not planned

- Optimising the generated program. kqcc competes with `gcc -O0` on how
  long compiling takes.
- Other operating systems or processors.
- C++.
