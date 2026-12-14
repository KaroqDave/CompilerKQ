// expect-error: link failed: undefined reference to 'crc32'
#include <zlib.h>

int main(void) { return crc32(0, 0, 0); }
