#define _DEFAULT_SOURCE
#include <endian.h>
#include <stdint.h>

int main(void) {
    uint64_t wide = htole64(0x1122334455667788);
    uint16_t half = le16toh(0x12345);
    _Static_assert(_Generic(htole32(1ll), uint32_t: 1, default: 0), "type");
    if (wide != 0x1122334455667788 || half != 0x2345) return 1;
    return be32toh(htobe32(5)) + htole32(0x100000002) - 2;
}
