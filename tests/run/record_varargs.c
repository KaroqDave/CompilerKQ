#include <stdarg.h>

struct Big { char bytes[129]; };
struct Pair { double a, b; };
struct Mix { double x; int y; };
union Small { int n; float f; };

static struct Mix read_mix(va_list ap) { return va_arg(ap, struct Mix); }

static int sum(int n, ...) {
    va_list ap, copy;
    va_start(ap, n);
    struct Mix m = read_mix(ap);
    for (int i = 0; i < 6; i++)
        if (va_arg(ap, double) != i) return 1;
    va_copy(copy, ap);
    // Only one XMM register remains. The pair goes on the stack.
    struct Pair p = va_arg(ap, struct Pair);
    struct Pair q = va_arg(copy, struct Pair);
    va_end(copy);
    double d = va_arg(ap, double);
    int k = va_arg(ap, union Small).n;
    struct Big b = va_arg(ap, struct Big);
    double tail = va_arg(ap, double);
    va_end(ap);
    return n + m.x + m.y + p.a + q.b + d + k + b.bytes[128] + tail;
}

int main(void) {
    struct Big b = {{[128] = 8}};
    return sum(1, (struct Mix){2, 3}, 0., 1., 2., 3., 4., 5.,
               (struct Pair){4, 5}, 6., (union Small){7}, b, 6.);
}
