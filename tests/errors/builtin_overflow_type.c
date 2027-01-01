// expect-error: 2:62: error: the result has a different type
int f(int a, long *p) { return __builtin_sadd_overflow(a, 1, p); }
