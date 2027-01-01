// expect-error: 2:40: error: global initializer must be a constant
int f(int n) { static __thread int m = n; return m; }
