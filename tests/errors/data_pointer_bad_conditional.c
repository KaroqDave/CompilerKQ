// expect-error: 2:36: error: incompatible conditional operands
int main(void) { int x; int *p = 1 ? &x : 3; return 0; }
