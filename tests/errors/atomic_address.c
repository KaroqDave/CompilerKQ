// expect-error: 2:39: error: expected a pointer to an integer or a pointer
int f(int x) { return __atomic_load_n(x, 0); }
