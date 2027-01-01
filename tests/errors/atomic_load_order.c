// expect-error: 2:43: error: __ATOMIC_RELEASE is not a valid memory order for a load
int f(int *p) { return __atomic_load_n(p, __ATOMIC_RELEASE); }
