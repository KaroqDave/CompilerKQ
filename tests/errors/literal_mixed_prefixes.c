// expect-error: 2:22: error: a string prefix must match the first of the adjacent literals
int *p = (int *)L"a" U"b";
