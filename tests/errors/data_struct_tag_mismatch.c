// expect-error: 4:20: error: incompatible types in conversion
struct A { int x; } a;
struct B { int x; } b;
int main(void) { a = b; return 0; }
