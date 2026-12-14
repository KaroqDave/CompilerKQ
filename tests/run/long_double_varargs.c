#include <stdarg.h>

static long double sum(int tag, long double base, ...) {
    va_list ap;
    va_start(ap, base);
    long double result = base;
    // The ninth double leaves the overflow cursor eight bytes short
    // of the alignment needed for the next long double.
    for (int i = 0; i < 9; i++) result += va_arg(ap, double);
    result += va_arg(ap, long double);
    int check = va_arg(ap, int);
    result -= va_arg(ap, long double);
    result += va_arg(ap, double);
    va_end(ap);
    return check == tag ? result : 0;
}

int main(void) {
    long double n = sum(42, 0x1p63L, 1., 2., 3., 4., 5., 6., 7., 8., 9.,
                        1.0L, 42, 0x1p63L, 0.25);
    return n != 46.25L;
}
