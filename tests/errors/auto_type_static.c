// expect-error: 2:34: error: __auto_type requires an automatic variable
int f(void) { static __auto_type x = 1; return x; }
