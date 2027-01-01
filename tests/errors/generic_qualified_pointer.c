// expect-error: 2:24: error: no matching generic association
int f(int *p) { return _Generic(p, const int *: 1, volatile int *: 2); }
int main(void) { return 0; }
