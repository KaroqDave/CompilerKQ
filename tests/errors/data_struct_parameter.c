// expect-error: 3:10: error: incomplete object type
struct A;
int read(struct A a) { return 0; }
