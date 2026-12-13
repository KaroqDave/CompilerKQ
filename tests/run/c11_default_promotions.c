#include <stdarg.h>
#include <stdio.h>
static void report(const char *fmt, ...) {
    va_list args;
    va_start(args, fmt);
    vprintf(fmt, args);
    va_end(args);
}
int main(void) {
    float f = -3.25f;
    signed char x = -127;
    unsigned short s = 65535;
    report("%d %d %.2f %llu\n", x, s, f, ~0ULL);
    return 0;
}
