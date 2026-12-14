// expect-error: 2:40: error: the left side of an assignment must be a variable
void f(int *p) { __atomic_load_n(p, 0) = 2; }
