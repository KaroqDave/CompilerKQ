// expect-error: 2:24: error: unsupported atomic operation '__atomic_exchange_n'
int f(int *p) { return __atomic_exchange_n(p, 1, 0); }
