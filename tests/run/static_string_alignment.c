#include <stdint.h>
#include <stdio.h>
#include <wchar.h>

char before = 1;
char text[100] __attribute__((aligned(64))) = "abc";
static char small[] __attribute__((aligned(128))) = "d";
wchar_t wide[3] __attribute__((aligned(256))) = L"ef";
__thread char each[] __attribute__((aligned(64))) = "gh";

int main(void) {
    static char odd = 2, local[5] __attribute__((aligned(512))) = "ij";
    printf("%d%s%s%ls%s%d%s\n", before, text, small, wide, each, odd, local);
    return (uintptr_t)text % 64 + (uintptr_t)small % 128 + (uintptr_t)wide % 256
        + (uintptr_t)each % 64 + (uintptr_t)local % 512;
}
