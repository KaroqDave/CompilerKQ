// link: -lz
#include <stdio.h>
#include <string.h>
#include <zlib.h>

int main(void) {
    unsigned char data[] = "one\0two\0three";
    unsigned char packed[128], restored[sizeof data];
    unsigned long size = compressBound(sizeof data);
    unsigned long len = sizeof restored;
    if (size > sizeof packed) return 1;
    if (compress2(packed, &size, data, sizeof data, Z_BEST_SPEED) != Z_OK) return 2;
    if (uncompress(restored, &len, packed, size) != Z_OK) return 3;
    if (len != sizeof data || memcmp(data, restored, len)) return 4;
    printf("%lu %lx\n", len, crc32(0, restored, len));
    return 0;
}
