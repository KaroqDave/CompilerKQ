// expect-error: 3:16: error: array element contains a flexible array member
struct S { int n; int a[]; };
struct S table[2];
