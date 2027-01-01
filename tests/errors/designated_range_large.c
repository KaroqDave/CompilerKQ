// expect-error: 2:13: error: array range is too large
char a[] = {[0 ... 2000000] = 1};
