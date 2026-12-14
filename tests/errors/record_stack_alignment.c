// expect-error: 3:27: error: stack alignment above 16 is not supported
struct __attribute__((aligned(64))) S { int x; };
int main(void) { struct S s; }
