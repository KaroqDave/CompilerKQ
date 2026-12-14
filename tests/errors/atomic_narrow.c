// expect-error: 2:42: error: expected a pointer to a 32-bit or 64-bit integer
int f(short *p) { return __atomic_load_n(p, 0); }
