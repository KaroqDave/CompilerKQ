// expect-error: 3:25: error: struct member contains a flexible array member
struct S { int n; int a[]; };
struct Outer { struct S s; };
