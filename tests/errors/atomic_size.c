// expect-error: 2:57: error: expected a pointer to a scalar of 1, 2, 4 or 8 bytes
void f(long double *p, long double *q) { __atomic_store(p, q, 0); }
