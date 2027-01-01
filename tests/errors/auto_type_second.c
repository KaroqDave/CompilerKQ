// expect-error: 2:32: error: expected ';', found ','
int f(void) { __auto_type x = 1, y = 2; return x; }
