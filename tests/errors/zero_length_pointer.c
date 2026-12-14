// expect-error: 3:15: error: incompatible types in conversion
struct S { int n; int a[0]; } s;
int (*p)[2] = &s.a;
