#include <stdarg.h>

float halve(float x) { return x / 2; }

// g spills while seven vector registers are still free. The next three
// named stack parameters alternate between vector and integer classes.
double mixed(int a, float x, int b, int c, int d, int e, int f, long g,
             double y, float z, double u, float v, double w, float s, double t,
             float i, unsigned short h, double j, ...) {
    if (a != 1 || b != 2 || c != 3 || d != 4 || e != 5 || f != 6) return -1;
    if (x != 1.5 || y != 2.5 || z != 3.5 || u != 4.5) return -2;
    if (v != 5.5 || w != 6.5 || s != 7.5 || t != 8.5) return -3;
    if (g != 9000000000L || h != 60000 || i != 9.5 || j != 10.5) return -4;
    va_list ap;
    va_start(ap, j);
    int n = va_arg(ap, int);
    double tail = va_arg(ap, double);
    va_end(ap);
    return i + j + n * tail;
}

int main(void) {
    double n = mixed(1, halve(3), 2, 3, 4, 5, 6, 9000000000L,
                     2.5, 3.5f, 4.5, 5.5f, 6.5, halve(15), 8.5,
                     halve(19), 60000, 10.5, 3, halve(5));
    return n != 27.5;
}
