// expect-error: 4:33: error: bit-fields in packed records are not supported
#include <stdio.h>
#define PACKED __attribute__((__packed__))
struct PACKED Header { unsigned tag : 3; int length; };
