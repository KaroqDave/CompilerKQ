// expect-error: 3:6: error: conflicting types for 'puts'
#include <stdio.h>
long puts(const char *text);
