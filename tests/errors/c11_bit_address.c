// expect-error: 3:25: error: cannot take the address of this expression
struct S { unsigned x:3; } s;
int main(void) { return &s.x != 0; }
