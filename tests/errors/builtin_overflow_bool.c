// expect-error: 2:62: error: expected a pointer to an integer
int f(int a, _Bool *p) { return __builtin_add_overflow(a, 1, p); }
