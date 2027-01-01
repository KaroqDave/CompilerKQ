// expect-error: 2:51: error: expected an __ATOMIC_* memory order
long f(long *p) { return __atomic_add_fetch(p, 1, 6); }
