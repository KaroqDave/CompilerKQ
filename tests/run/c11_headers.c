#include <stddef.h>
#include <stdbool.h>
#include <stdint.h>
#include <limits.h>
#include <stdio.h>
struct Row { char id; uint64_t value; int arr[4]; };
_Static_assert(CHAR_BIT == 8 && INT_MAX == 2147483647, "integer limits");
_Static_assert(sizeof(uintptr_t) == sizeof(void *), "pointer width");
int main(void) {
    uint32_t mask = UINT32_MAX;
    int16_t n = -7;
    bool ok = mask > INT_MAX;
    size_t off = offsetof(struct Row, arr[2]);
    printf("%zu %zu %d %u %d\n", off, _Alignof(struct Row), n, mask, ok);
    return ok ? 0 : 1;
}
