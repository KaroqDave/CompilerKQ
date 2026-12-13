// expect-error: 3:8: error: unsupported record parameter layout
struct S { int n; int a[]; };
void f(struct S s);
