// expect-error: 2:37: error: expected array alignment of 1, 2, 4, 8 or 16
char data[3] __attribute__((aligned(32))) = {0};
