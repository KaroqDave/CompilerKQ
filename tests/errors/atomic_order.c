// expect-error: 2:41: error: __ATOMIC_ACQUIRE is not a valid memory order for a store
void f(int *p) { __atomic_store_n(p, 1, 2); }
