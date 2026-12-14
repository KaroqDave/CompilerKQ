// expect-error: 3:30: error: pointer arithmetic on a zero-length array
struct S { int n; int a[0]; } s;
int main(void) { return &s.a - &s.a; }
