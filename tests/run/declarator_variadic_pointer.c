#include <stdarg.h>

typedef int Sum(int, ...);
Sum total;
int total(int n, ...) {
    va_list ap;
    va_start(ap, n);
    int result = 0;
    for (int i = 0; i < n; ++i) result += va_arg(ap, int);
    va_end(ap);
    return result;
}

int main(void) {
    int (*sum)(int, ...) = total;
    return sum(7, 1, 2, 3, 4, 5, 6, 21);
}
