# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

### Added

- Compiles functions that return `int` and take no parameters, with `return`
  statements whose value is a decimal, hexadecimal or octal integer constant.
- Writes a statically linked ELF executable for x86-64 Linux directly, without
  an assembler or a linker.
- Reports errors as `file:line:col`, with the source line and a caret under
  the place the error was found.
- `-o <output>`, `--help` and `--version` options.
- Test suite that compares every test program against the one gcc builds from
  the same source.
