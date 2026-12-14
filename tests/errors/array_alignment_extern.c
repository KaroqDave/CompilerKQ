// expect-error: 2:20: error: increased array alignment requires an initializer
extern char data[] __attribute__((aligned(4)));
