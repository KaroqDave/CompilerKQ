// expect-error: 2:23: error: call to undeclared function '__builtin_shuffle'
int f(int a) { return __builtin_shuffle(a, a); }
