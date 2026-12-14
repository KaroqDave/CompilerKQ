// expect-error: 3:10: error: incomplete object type
struct A;
struct A f(void) { return 1; }
