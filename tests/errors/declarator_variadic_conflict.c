// expect-error: 3:5: error: conflicting types for 'use'
int use(int (*)(int, ...));
int use(int (*)(int));
