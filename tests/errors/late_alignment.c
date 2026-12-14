// expect-error: 3:13: error: alignment conflicts with earlier definition
char pad = 1, bytes[2] = {0};
extern char bytes[2] __attribute__((aligned(8)));
