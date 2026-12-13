// expect-error: 2:23: error: flexible array must be the last member of a nonempty struct
struct S { int n; int a[]; int last; };
