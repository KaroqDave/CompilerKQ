// expect-error: 2:17: error: zero-length array must be the last member of a nonempty struct
struct S { char x[0]; };
