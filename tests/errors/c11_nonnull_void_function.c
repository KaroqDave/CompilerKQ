// expect-error: 2:17: error: incompatible types in conversion
int (*f)(int) = (void *)1;
