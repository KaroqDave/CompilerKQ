// expect-error: 2:38: error: expected a pointer to a 32-bit or 64-bit integer
void f(double *p) { __atomic_store_n(p, 0, 0); }
