// expect-error: 2:24: error: incompatible types in conversion
int f(int *p) { return __atomic_store_n(p, 42, 0); }
