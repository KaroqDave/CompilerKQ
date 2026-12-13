// expect-error: 2:38: error: cannot initialize a flexible array member
struct S { int n; int a[]; } s = {1, {2}};
