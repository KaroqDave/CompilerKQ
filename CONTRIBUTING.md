# Contributing

Thanks for your interest in kqcc. This page covers how to build and test it,
and what a change needs before it can be merged.

## Setup

You need x86-64 Linux, Rust 1.85 or newer, and gcc. gcc is the reference the
tests compare against.

```sh
cargo build
cargo test
```

Before opening a pull request, run what CI runs:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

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

**Follow the roadmap.** The [roadmap](README.md#roadmap) is worked through in
order. If you want to add something from a later step, open an issue first.

## Adding a test

A test is one C file. No registration is needed; the harness in
[`tests/suite.rs`](tests/suite.rs) picks up every `.c` file in the two folders.

**A program that must work** goes in `tests/run`. It is compiled with kqcc and
with `gcc -O0`, both executables are run, and their exit status and standard
output must match. The program therefore needs defined behaviour: if gcc is
free to do something else, the test proves nothing.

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

Keep each test to one behaviour and name the file after it.

## Code style

- `cargo fmt` decides the formatting.
- Comment the *why*, not the *what*: a rule from the C standard, a requirement
  of the ABI or the kernel, a reason a simpler approach does not work. Leave
  out comments that restate the code.
- Error messages are for the person who wrote the C program. Say what was
  expected and what was found, and point at the exact place.
- Every instruction the code generator emits gets a named method on `Asm`, so
  that raw opcode bytes appear in one place only.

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

For security issues, see [SECURITY.md](SECURITY.md).
