# Security Policy

kqcc reads C sources, included files, object files and archives. It may
run gcc to locate installed headers. Its built-in linker writes ELF
executables directly. kqcc stages each output in an unnamed file or
a private temporary directory next to its destination. Use a trusted
output directory. A single-input compiler process can raise its own
soft stack limit to 256 MiB within the existing hard limit.

Compile untrusted inputs in isolation, without access to sensitive files.
An include can name an absolute path, and `-E` can print its contents.
Use a trusted `PATH` for header discovery.

## Incremental builds

Keep the directory passed to `--incremental` private and separate from
inputs and outputs. A cache can contain source and header text, paths,
command-line definitions, warnings and machine code. `--ripple` also
saves a copy of the previous traced output. Avoid publishing these files
in bug reports or sharing a writable cache across trust boundaries.

Cache checks detect stale inputs and accidental corruption. They do
not authenticate the writer. Use a fresh directory or omit
`--incremental` if the cache came from an untrusted source.
`--verify-objects` still uses the header and function caches.

## What counts as a security issue

- Inputs that make kqcc write outside the requested outputs, cache and
  temporary directories.
- Source code that makes kqcc execute arbitrary commands while compiling.
- Memory corruption in kqcc itself.

Please report the following as ordinary
[issues](https://github.com/KaroqDave/CompilerKQ/issues) unless they
also have a security impact.

- kqcc crashing, hanging or using excessive memory on some input.
- kqcc generating wrong code.

## About the programs kqcc produces

Executables written by kqcc are loaded at a fixed address and carry none of
the hardening gcc and clang apply by default, such as position-independent
code and stack protectors. Their stack is not executable. Do not use kqcc to
build software that handles untrusted input.

## Supported Versions

Only the latest commit on `main` receives fixes. The first release is
[v0.1.0](https://github.com/KaroqDave/CompilerKQ/releases/tag/v0.1.0).

## Reporting a Vulnerability

Open a [GitHub security advisory](https://github.com/KaroqDave/CompilerKQ/security/advisories/new)
with:

- The kqcc version (`kqcc --version`) or commit.
- The source file and command line that trigger the problem.
- What happened, and what you expected.
