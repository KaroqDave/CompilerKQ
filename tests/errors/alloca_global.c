// expect-error: 2:11: error: alloca outside a function
void *p = __builtin_alloca(4);
