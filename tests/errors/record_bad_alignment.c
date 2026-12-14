// expect-error: 2:31: error: expected a power-of-two alignment up to 64
struct __attribute__((aligned(3))) S { int x; };
