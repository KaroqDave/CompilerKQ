// expect-error: 2:34: error: this attribute is not supported after a type
int __attribute__((aligned(16))) __attribute__((aligned(4))) x;
