#include <stdlib.h>
#include <stdio.h>
#include <math.h>

int main(void) {
    char *end;
    long double x = strtold("1.0000000000000000001!", &end);
    if (*end != '!' || x - 1 != 0x1p-63L) return 1;
    // Every discarded return must also be popped from the x87 stack.
    for (int i = 0; i < 40; ++i) strtold("2", 0);
    printf("%La %.21Lg %.3Lf\n", x, strtold("1e4000", 0), x + 1.25);
    long double nan = strtold("nan", 0);
    if (!nan || nan == nan || !(nan != nan)) return 2;
    return nan < x || nan <= x || nan > x || nan >= x;
}
