// expect-error: 2:25: error: array bound must have integer type
int f(double n) { int a[n]; return 0; }
