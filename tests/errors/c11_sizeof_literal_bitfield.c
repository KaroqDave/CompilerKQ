// expect-error: 3:25: error: sizeof applied to a bit-field
struct S { unsigned b:3; };
int main(void) { return sizeof (struct S){0}.b; }
