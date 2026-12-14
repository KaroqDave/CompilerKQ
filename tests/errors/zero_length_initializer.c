// expect-error: 2:45: error: cannot initialize a zero-length array member
struct S { int n; char a[0]; } s = {.n = 1, .a = "bad"};
