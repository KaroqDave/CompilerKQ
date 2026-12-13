// expect-error: 3:21: error: expected an integer or pointer
struct A { int x; } a;
int main(void) { if (a) return 1; return 2; }
