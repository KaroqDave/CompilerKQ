// expect-error: 2:25: error: cannot initialize a variable length array
int f(int n) { int a[n] = {1}; return a[0]; }
