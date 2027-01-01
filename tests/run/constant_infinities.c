#include <math.h>
#include <stdio.h>
#include <string.h>

static double wide = 1e10000f, infinite = INFINITY, overflow = 1e308 * 10, below = -INFINITY;
static float missing = NAN, invalid = 0.0f / 0.0f, narrowed = (float)1e300, zero = 1.0f / 0.0f;
static double widened = NAN, lost = INFINITY - INFINITY, negative = -(0.0 / 0.0);
static double passed = -NAN * 2.0, first = -NAN + NAN;
static long double extended = INFINITY, hole = 0.0L / 0.0L, product = INFINITY * 0.0L;
static long double kept = -(0.0L / 0.0L) * 2.0L;
static double rounded = 1e4000L;
static _Bool set = NAN;
static int compared = (NAN == NAN) + 2 * (NAN != NAN) + 4 * (INFINITY > 1) + 8 * (NAN < 1);

// The sign of a NaN shows in the output of printf.
static void show(const void *value, size_t size) {
    const unsigned char *bytes = value;
    while (size--) printf("%02x", bytes[size]);
    putchar('\n');
}

int main(void) {
    double values[] = {wide, infinite, overflow, below, widened, lost, negative, passed, first, rounded};
    float floats[] = {missing, invalid, narrowed, zero};
    for (int i = 0; i < 10; i++) show(&values[i], sizeof(double));
    for (int i = 0; i < 4; i++) show(&floats[i], sizeof(float));
    show(&extended, 10);
    show(&hole, 10);
    show(&product, 10);
    show(&kept, 10);
    printf("%d %d\n", set, compared);
    return 0;
}
