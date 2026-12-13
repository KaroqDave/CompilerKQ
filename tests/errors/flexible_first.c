// expect-error: 2:17: error: flexible array must be the last member of a nonempty struct
struct S { char x[]; };
