// expect-error: 4:43: error: cannot pass a record with a flexible array member by value
#include <stdarg.h>
struct A { int n; double a[]; };
int f(va_list args) { return va_arg(args, struct A).n; }
