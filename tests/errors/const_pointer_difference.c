// expect-error: 2:45: error: invalid operands for binary operator
long f(char **p, const char **q) { return p - q; }
int main(void) { return 0; }
