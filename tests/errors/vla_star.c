// expect-error: 2:13: error: '[*]' is only allowed in a function prototype
int f(int a[*]) { return 1; }
