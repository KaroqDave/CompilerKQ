// expect-error: 2:38: error: expected a pointer to an integer or a pointer
void f(double *p) { __atomic_store_n(p, 0, 0); }
