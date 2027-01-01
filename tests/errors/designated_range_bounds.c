// expect-error: 2:13: error: array designator is out of bounds
int a[3] = {[2 ... 3] = 1};
