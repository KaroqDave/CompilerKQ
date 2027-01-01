// expect-error: 3:27: error: an array range requires a constant initializer
int next(void);
int f(void) { int a[3] = {[0 ... 2] = next()}; return a[1]; }
