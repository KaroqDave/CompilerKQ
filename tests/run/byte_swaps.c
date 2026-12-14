#include <byteswap.h>
#include <stdio.h>
static unsigned long x = __builtin_bswap64(0x0123456789abcdefUL);
int main(void) {
    unsigned short s = 0xff01;
    unsigned i = 0x1234ff80;
    printf("%x %x %lx %lx\n", (unsigned)bswap_16(s++), bswap_32(i++),
           bswap_64(x), x);
    return s == 0xff02 && i == 0x1234ff81 ? 42 : 1;
}
