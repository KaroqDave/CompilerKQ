# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

### Fixed

- Refuse to overwrite the input source and preserve an existing executable
  if writing its replacement fails.
- Enforce the nesting limit across combinations of expression operators.
- Reject backslash-newline continuations, including inside comments, rather
  than compiling code that should be commented out.

### Added

- Object pointers, pointer arithmetic, fixed-size arrays and indexing.
- Structs with `.` and `->` member access, nested members and assignment.
- Signed `char`, character constants, escaped strings and char array initialisers.
- Global variables with zero, constant and address initialisers.
- Functions with integer or pointer parameters and results, calls with any
  number of arguments, recursion and prototypes.
- Local variables with initialisers, block scope and shadowing.
- The arithmetic, bitwise, shift, comparison and logical operators, `?:`, the
  comma operator, assignment and the compound assignments, `++` and `--`.
- `if`/`else`, `while`, `do`/`while`, `for`, `break` and `continue`.
- Errors for undeclared names, wrong argument counts, assignments to
  something that is not a variable, and for the parts of C that are not
  supported yet, named as such.
- A limit of 10,000 nesting levels, reported as an error when exceeded.
- Writes a statically linked ELF executable for x86-64 Linux directly, without
  an assembler or a linker.
- Reports errors as `file:line:col`, with the source line and a caret under
  the place the error was found.
- `-o <output>`, `--help` and `--version` options.
- Test suite that compares every test program against the one gcc builds from
  the same source.
