// expect-error: 2:36: error: the left side of an assignment must be a variable
int main(void) { int a[2], b[2]; a = b; return 0; }
