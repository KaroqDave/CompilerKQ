// expect-error: 3:25: error: incomplete object type
struct S { int n; int a[]; } s;
int main(void) { return sizeof(s.a); }
