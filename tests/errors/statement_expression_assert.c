// expect-error: 2:25: error: static assertion failed: "size"
int f(void) { return ({ _Static_assert(0, "size"); 1; }); }
