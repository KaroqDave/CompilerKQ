// expect-error: 2:30: error: global initializer must be a constant
int n; int *p = &n; int *q = p;
