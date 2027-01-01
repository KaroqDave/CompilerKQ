// expect-error: 2:32: error: global initializer must be a constant
void f(void) { static long n = (long)&&a - 1; a:; static int d = &&a - &&a; }
