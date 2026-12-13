// expect-error: 3:28: error: va_start requires a variadic function
#include <stdarg.h>
void f(int x) { va_list v; va_start(v, x); }
