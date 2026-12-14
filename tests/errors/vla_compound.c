// expect-error: 2:23: error: variably modified compound literal
int f(int n) { return (int[n]){1}[0]; }
