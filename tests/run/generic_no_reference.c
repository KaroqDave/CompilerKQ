extern int missing;
static int unused(void);
int value = _Generic((int *){ &missing }, int *: 3);
int main(void) { return _Generic(unused(), int: value); }
