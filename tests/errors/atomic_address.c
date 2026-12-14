// expect-error: 2:39: error: expected a pointer to a 32-bit or 64-bit integer
int f(int x) { return __atomic_load_n(x, 0); }
