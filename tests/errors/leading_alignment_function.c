// expect-error: 2:43: error: this alignment attribute requires an object
__attribute__((aligned(32))) static void *f(void);
