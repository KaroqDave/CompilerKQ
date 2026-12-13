// expect-error: 3:51: error: va_start requires the last named parameter
#include <stdarg.h>
int f(int x, int y, ...) { va_list v; va_start(v, x); return 0; }
