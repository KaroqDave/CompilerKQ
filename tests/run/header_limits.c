#include <float.h>
#include <math.h>

static double huge = HUGE_VAL;
static float single = HUGE_VALF;

int main(void) {
    return FLT_RADIX != 2 || FLT_MANT_DIG != 24 || DBL_MANT_DIG != 53 ||
           FLT_DIG != 6 || DBL_DIG != 15 || DBL_MAX_10_EXP != 308 ||
           FLT_MIN_EXP != -125 || DBL_MAX_EXP != 1024 ||
           DBL_EPSILON != 0x1p-52 || FLT_EPSILON != 0x1p-23f ||
           FLT_MIN != 0x1p-126f || DBL_MIN != 0x1p-1022 ||
           !(huge > DBL_MAX && single > FLT_MAX);
}
