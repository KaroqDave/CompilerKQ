// expect-error: 3:64: error: va_arg requires a promoted scalar type
#include <stdarg.h>
int f(int x, ...) { va_list v; va_start(v,x); return va_arg(v, float); }
