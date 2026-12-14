// expect-error: 2:41: error: expected __ATOMIC_RELAXED or __ATOMIC_SEQ_CST
void f(int *p) { __atomic_store_n(p, 1, 2); }
