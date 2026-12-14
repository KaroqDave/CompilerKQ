// expect-error: 4:8: error: '__attribute__((__packed__))' is not supported yet
#include <stdio.h>
#define PACKED __attribute__((__packed__))
struct PACKED Header { char tag; int length; };
int main(void) { return sizeof(struct Header); }
