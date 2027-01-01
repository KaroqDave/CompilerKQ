// expect-error: 2:57: error: duplicate generic association
int f(int n) { return _Generic(n, int: 0, const int: 1, int const: 2); }
int main(void) { return 0; }
