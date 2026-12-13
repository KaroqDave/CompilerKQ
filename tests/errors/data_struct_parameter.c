// expect-error: 3:10: error: passing structs by value is not supported yet
struct A { int x; };
int read(struct A a) { return a.x; }
