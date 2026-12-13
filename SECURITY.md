# Security Policy

kqcc reads the source file and files named by `#include`. It may invoke gcc
to locate installed headers and to link an object against the system C
library. It writes temporary files next to the requested output. Compile
untrusted source only in an isolated environment without sensitive files:
a header name can be an absolute path, and `-E` can print included contents.

## What counts as a security issue

- Source code that makes kqcc write outside the requested output and its
  temporary working directory.
- Source code that makes kqcc execute arbitrary commands while compiling.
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
