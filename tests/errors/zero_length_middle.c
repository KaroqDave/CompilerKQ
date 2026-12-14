// expect-error: 2:23: error: zero-length array must be the last member of a nonempty struct
struct S { int n; int a[0]; int last; };
