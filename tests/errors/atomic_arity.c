// expect-error: 2:47: error: expected ',', found ')'
int f(int *p) { return __atomic_fetch_add(p, 1); }
