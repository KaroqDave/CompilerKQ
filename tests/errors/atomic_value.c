// expect-error: 2:46: error: incompatible types in conversion
int f(int *p) { return __atomic_sub_fetch(p, p, 0); }
