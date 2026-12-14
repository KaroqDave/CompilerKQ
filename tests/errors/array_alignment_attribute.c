// expect-error: 2:37: error: expected a power-of-two alignment up to 16
char data[3] __attribute__((aligned(32))) = {0};
