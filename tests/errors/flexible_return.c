// expect-error: 3:10: error: cannot return a record with a flexible array member
struct A { int n; double a[]; };
struct A f(void);
