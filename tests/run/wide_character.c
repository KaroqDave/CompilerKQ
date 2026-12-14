#include <stdio.h>
#define WIDE(x) L ## x
#if L'\u03c0' != 960
#error wrong wide value
#endif
int main(void) {
    printf("%d %d %d %d %d\n", L'\0', L'é', L'\U0001F600', WIDE('x'), L'\x4321');
}
