# Repository Guidelines

kqcc is a C compiler for x86-64 Linux, written in Rust. It preprocesses and
compiles C files in parallel, writes ELF objects and links executables with
its built-in linker. Incremental builds can reuse objects, headers and functions.

## Where things are

- `src/` holds the compiler, one module per stage. The table in
  [README.md](README.md#how-it-works) says what each does.
- `tests/run/` and `tests/errors/` hold the C test programs, and
  `tests/suite.rs` is the harness that runs them.
- `tools/` holds Python scripts that test kqcc with random programs, check
  stack alignment and feed it broken input. CONTRIBUTING.md says how to run
  them.
- [CONTRIBUTING.md](CONTRIBUTING.md) has the build and test commands, the code
  style, and the rules every change follows.
- [ROADMAP.md](ROADMAP.md) lists the open steps and [TODO.md](TODO.md) the
  performance goals.
- [HISTORY.md](HISTORY.md) holds completed steps and past measurements.

## What to read

Before a change, read this file and the parts of CONTRIBUTING.md that apply
to it. For roadmap work, also read the current step in ROADMAP.md.

HISTORY.md, README.md, CHANGELOG.md and BUSYBOX.md are long. Do not read
them in full; search for the heading or step you need and read that section.
Add new measurements to HISTORY.md, not to the files above.

## Rules

- **No dependencies.** Do not add a crate to `Cargo.toml`, for the compiler or
  for the tests.
- **One roadmap step at a time.** Work on the step of the
  [roadmap](ROADMAP.md) that is in progress. Do not add syntax or
  features from later steps as a side effect.
- **Tests alongside the change.** Each new behaviour gets a file in `tests/run`
  or `tests/errors` in the same commit.
- **Run the tools after changing the parser or the code generator,** and
  extend `tools/random_programs.py` and `tools/malformed_inputs.py` when a
  change adds syntax.
- **Unsupported input is an error.** Never accept source that the code
  generator does not handle correctly.
- **Keep the documents in step.** When a roadmap step is finished, tick it and
  move it from ROADMAP.md to [HISTORY.md](HISTORY.md#steps-for-v020), update
  "What works today" in the README, and add an entry to
  [CHANGELOG.md](CHANGELOG.md).

Before finishing, run:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Commit & Pull Request Guidelines

History uses Conventional Commit prefixes (`feat:`, `fix:`, `docs:`, `test:`,
`perf:`, `chore:`). Keep commits scoped.

**No AI attribution anywhere in this repository.** Commits and pull requests
carry no `Co-Authored-By:` trailer naming an assistant, no "Generated with"
footer, and no tool byline. The author of a commit is the person who owns the
work. This applies whether or not a tool's default settings add one: check the
message before committing, and strip it if it appeared. The same goes for
generated files, code comments, and release notes.
