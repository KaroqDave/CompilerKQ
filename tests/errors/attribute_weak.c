// expect-error: 2:1: error: '__attribute__((weak))' is not supported yet
__attribute__((weak)) int f(void) { return 1; }
