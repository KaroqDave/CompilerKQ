// expect-error: 2:44: error: expected a pointer matching the atomic type
void f(int *p, long *q) { __atomic_load(p, q, 0); }
