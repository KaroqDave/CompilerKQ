// expect-error: 2:24: error: unsupported atomic operation '__atomic_fetch_max'
int f(int *p) { return __atomic_fetch_max(p, 1, 0); }
