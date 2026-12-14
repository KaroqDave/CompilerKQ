// expect-error: 4:48: error: cannot pass a record with a flexible array member by value
struct A { int n; double a[]; };
int f(int x, ...);
int main(void) { struct A a = {1}; return f(1, a); }
