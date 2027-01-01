// expect-error: 2:37: error: expected a power-of-two alignment up to 4096
char data[3] __attribute__((aligned(8192))) = {0};
