// expect-error: 2:38: error: expected a pointer to a 32-bit or 64-bit integer
void f(int **p) { __atomic_fetch_add(p, 1, 0); }
