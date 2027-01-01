// expect-error: 2:34: error: computed goto in a function with a variable length array
int f(int n) { int a[n]; a: goto *&&a; }
