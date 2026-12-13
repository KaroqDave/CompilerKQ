// expect-error: 3:25: error: sizeof applied to a bit-field
struct S { int x:2; } s;
int main(void) { return sizeof s.x; }
