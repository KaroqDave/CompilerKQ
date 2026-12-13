# Security Policy

kqcc reads the one source file it is given and writes the one output file it
is told to. It starts no other program and uses no network. It contains no
`unsafe` Rust.

## What counts as a security issue

- Source code that makes kqcc read or write a file other than its input and
  its output.
- Source code that makes kqcc run code or another program while compiling.
- Memory corruption in kqcc itself.

These are bugs, but not security issues. Please report them as ordinary
[issues](https://github.com/KaroqDave/CompilerKQ/issues):

- kqcc crashing, hanging or using excessive memory on some input.
- kqcc generating wrong code.

## About the programs kqcc produces

Executables written by kqcc are loaded at a fixed address and carry none of
the hardening gcc and clang apply by default, such as position-independent
code and stack protectors. Their stack is not executable. Do not use kqcc to
build software that handles untrusted input.

## Supported Versions

Only the latest commit on `main` receives fixes. There are no releases yet.

## Reporting a Vulnerability

Open a [GitHub security advisory](https://github.com/KaroqDave/CompilerKQ/security/advisories/new)
with:

- The kqcc version (`kqcc --version`) or commit.
- The source file and command line that trigger the problem.
- What happened, and what you expected.
