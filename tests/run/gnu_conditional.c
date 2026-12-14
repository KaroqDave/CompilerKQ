static int n;
static int next(void) { return n++; }
int main(void) {
    int zero = next() ?: 42;
    int one = next() ?: next();
    int *p = 0;
    int *q = p ?: &one;
    double d = 0.125;
    double result = d++ ?: 0;
    return n == 2 && *q == 1 && result == 0.125 && d == 1.125 ? zero : 0;
}
