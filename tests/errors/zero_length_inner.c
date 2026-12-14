// expect-error: 2:28: error: array bound must be a positive integer constant
struct S { int n; int a[3][0]; };
