// expect-error: 2:36: error: incompatible types in conversion
int main(void) { int *p; char c; p = &c; return 0; }
