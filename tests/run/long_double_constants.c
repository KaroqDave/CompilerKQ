#include <float.h>
#include <stddef.h>

struct item { char first; long double value; int last; };
_Static_assert(sizeof(long double) == 16 && _Alignof(long double) == 16, "storage");
_Static_assert(offsetof(struct item, value) == 16 && sizeof(struct item) == 48, "padding");
_Static_assert(_Generic(1.0L + 1.0, long double: 1, default: 0), "rank");
_Static_assert(LDBL_MANT_DIG == 64 && LDBL_MAX_EXP == 16384, "extended precision");

static long double exact = (1.0L + 0x1p-63L - 1) * 0x1p63L;
static long double decimal = 1.0000000000000000001l;
static long double limits[] = {LDBL_TRUE_MIN, LDBL_MIN, LDBL_MAX, -0.0L};
static struct item data = {3, -7.0L / 2.0L, 5};
static unsigned long large = (unsigned long)18446744073709551615.0L;
static long double integers[] = {-9223372036854775807LL - 1, ~0UL, 123.5f};
static int positive = 1.0L + LDBL_EPSILON > 1;
static double rounded = 0x1.0000000000000802p0L;

int main(void) {
    if (exact != 1 || decimal - 1 != LDBL_EPSILON || !positive) return 1;
    if (limits[0] <= 0 || limits[0] * 0x1p63L != limits[1]) return 2;
    if (limits[2] / 2 != 0x1.fffffffffffffffep16382L || limits[3]) return 3;
    if (data.value != -3.5 || data.last != 5 || (unsigned long)&data.value % 16) return 4;
    if (large != ~0UL || integers[1] - 0x1p64L != -1) return 5;
    if (integers[0] != -0x1p63L || integers[2] != 123.5) return 6;
    return rounded != 0x1.0000000000001p0;
}
