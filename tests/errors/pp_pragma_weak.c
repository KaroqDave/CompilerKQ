// expect-error: 2:1: error: #pragma weak is not supported
#pragma weak f
int f(void) { return 1; }
