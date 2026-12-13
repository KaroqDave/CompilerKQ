// expect-error: 2:32: error: invalid compound assignment to pointer
int main(void) { int *p = 0; p *= 2; return 0; }
