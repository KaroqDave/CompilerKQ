// expect-error: 3:32: error: expected a va_list
#include <stdarg.h>
int main(void) { int x; va_end(x); return 0; }
