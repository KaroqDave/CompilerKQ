// expect-error: 2:62: error: expected __ATOMIC_RELAXED or __ATOMIC_SEQ_CST
long f(long *p, int order) { return __atomic_add_fetch(p, 1, order); }
