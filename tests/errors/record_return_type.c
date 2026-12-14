// expect-error: 4:12: error: incompatible types in conversion
struct A { int x; };
struct A f(void) {
    return (struct B { int x; }){1};
}
