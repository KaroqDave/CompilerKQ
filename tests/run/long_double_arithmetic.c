static long double values[3];
static int calls;
static long double *next(void) { return &values[calls++]; }
static long double identity(long double n) { return n; }

int main(void) {
    double long x = 0x1p63L;
    long double y = identity(x + 1) - identity(x);
    if (y != 1 || (double)(x + 1) != (double)x) return 1;
    if ((*next() = identity(3.5L)) != 3.5L || calls != 1) return 2;
    calls = 0;
    *next() *= identity(4);
    if (calls != 1 || values[0] != 14) return 3;
    long double *p = values;
    if ((*p)++ != 14 || --*p != 14 || (*p)-- != 14 || ++*p != 14) return 4;
    *p /= 2.0f;
    *p -= identity(0.25);
    *p += -0.5L;
    if (*p != 6.25 || y >= *p || *p <= y || !(y < *p && *p > y)) return 5;
    if (y ? -(*p / y) != -6.25L : 1) return 6;
    long double tiny = -0x1p-12000L;
    if (!tiny || !(_Bool)tiny || (_Bool)-0.0L || (int)tiny) return 7;
    // The expression tree is deeper than the x87 register stack.
    return identity(y+y+y+y+y+y+y+y+y+y+y+y) != 12;
}
