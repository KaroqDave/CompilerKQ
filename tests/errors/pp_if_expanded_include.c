// expect-error: 3:5: error: expected '(' after '__has_include', found '<'
#define PROBE __has_include <stdio.h>
#if PROBE
#endif
