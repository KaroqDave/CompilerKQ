// expect-error: 3:10: error: global initializer must be a constant
__thread int n;
int *p = &n;
