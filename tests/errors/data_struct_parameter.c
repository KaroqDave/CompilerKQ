// expect-error: 3:10: error: unsupported record parameter layout
struct A { double x; };
int read(struct A a) { return a.x; }
