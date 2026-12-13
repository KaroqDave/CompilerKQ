// expect-error: mapped.c:501:15: error: use of undeclared variable 'unknown'
#include <stdio.h>
#define ID(a) a
#line 500 "mapped.c"
int main(void) {
    return ID(unknown);
}
