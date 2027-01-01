#include <limits.h>
#include <stdio.h>

static int kind(int c) {
    switch (c) {
    case '0' ... '9': return 1;
    case 'a' ... 'z': case 'A' ... 'Z': return 2;
    case -5 ... 5: return 3;
    case INT_MIN ... -100: return 4;
    case 1000 ... INT_MAX: return 5;
    case 7 ... 7: return 6;
    default: return 0;
    case 8: return 7;
    }
}

static int wide(unsigned long n) {
    switch (n) {
    case 1UL << 40 ... ULONG_MAX - 1: return 1;
    case 0 ... 0xffffffff: return 2;
    case -1: return 3;
    }
    return 0;
}

static int narrow(unsigned char c, long n) {
    int total = 0;
    switch (c) { case 0x80 ... 0xff: total = 1; case 0 ... 0x1f: total += 2; }
    switch (n) { case LONG_MIN ... -1: total += 10; break; case 1 ... LONG_MAX: total += 20; }
    switch ((unsigned)n) { case 4000000000 ... 4294967295: total += 100; }
    return total;
}

int main(void) {
    int values[] = {INT_MIN, -101, -100, -99, -6, -5, 0, 5, 6, 7, 8, 9, 47, 48, 57, 58, 64, 65, 90,
                    91, 96, 97, 122, 123, 999, 1000, INT_MAX};
    for (int i = 0; i < (int)(sizeof values / sizeof *values); i++)
        printf("%d %d %d %d\n", kind(values[i]), wide(values[i]),
               wide((unsigned long)values[i] << 33), narrow(values[i], values[i]));
    printf("%d %d %d\n", wide(-1), wide(-2), narrow(3, LONG_MIN));
    return 0;
}
