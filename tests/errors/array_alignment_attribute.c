// expect-error: 2:51: error: expected a power-of-two alignment up to 16
int f(void) { char data[3] __attribute__((aligned(32))) = {0}; return data[0]; }
