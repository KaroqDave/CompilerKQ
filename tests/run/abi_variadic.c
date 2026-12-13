#include <stdarg.h>

int tail(va_list args) {
    long long big = va_arg(args, long long);
    int *p = va_arg(args, int *);
    if (big != 10000000000LL || *p != 17) return 1;
    // Integers reach the stack before doubles do. Once both classes have
    // overflowed they advance the same stack cursor.
    for (int i = 1; i <= 8; ++i) {
        int n = va_arg(args, int);
        double x = va_arg(args, double);
        if (n != i || x != i + 0.5) return 2;
    }
    return 0;
}

int check(int tag, double scale, ...) {
    va_list ap, copy;
    va_start(ap, scale);
    int ch = va_arg(ap, int);
    double x = va_arg(ap, double);
    va_copy(copy, ap);
    int a = tail(ap);
    int b = tail(copy);
    va_end(copy);
    va_end(ap);
    if (tag != 7 || scale != 0.25 || ch != -3 || x != 1.25) return 3;
    return a + 4 * b;
}

int main(void) {
    int value = 17;
    char ch = -3;
    int (*fn)(int, double, ...) = check;
    return fn(7, 0.25, ch, 1.25f, 10000000000LL, &value,
              1, 1.5, 2, 2.5, 3, 3.5, 4, 4.5,
              5, 5.5, 6, 6.5, 7, 7.5, 8, 8.5);
}
