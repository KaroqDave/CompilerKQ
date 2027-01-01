// expect-error: 2:25: error: only one array range per designation is supported
int a[3][3] = {[0 ... 1][0 ... 1] = 1};
