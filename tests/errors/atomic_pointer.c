// expect-error: 2:19: error: atomic arithmetic requires a pointer to an integer
void f(int **p) { __atomic_fetch_add(p, 0, 0); }
