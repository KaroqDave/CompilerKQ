// expect-error: 2:24: error: unsupported atomic operation '__sync_fetch_and_max'
int f(int *p) { return __sync_fetch_and_max(p, 1); }
