// expect-error: 2:49: error: incompatible types in conversion
int f(unsigned long *p) { return __builtin_clzl(p); }
