// expect-error: 2:45: error: expected an integer constant
int f(int a) { return __builtin_choose_expr(a, 1, 2); }
