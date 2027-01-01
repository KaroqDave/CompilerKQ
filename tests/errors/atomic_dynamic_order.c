// expect-error: 2:62: error: expected a constant __ATOMIC_* memory order
long f(long *p, int order) { return __atomic_add_fetch(p, 1, order); }
