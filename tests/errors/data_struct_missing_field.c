// expect-error: 3:27: error: no member named 'y'
struct S { int x; } s;
int main(void) { return s.y; }
