// expect-error: 2:15: error: '__uint128_t' is not supported yet
int f(void) { __uint128_t n = 1; return n; }
