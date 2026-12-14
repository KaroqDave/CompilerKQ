// expect-error: 2:16: error: global initializer must be a constant
static int n = __builtin_clzl(0);
