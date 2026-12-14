// expect-error: 6:65: error: incompatible types in conversion
#define _GNU_SOURCE 1
#define _FILE_OFFSET_BITS 64
#include <sys/resource.h>

int wrong(struct rlimit64 *p) { return getrlimit(RLIMIT_NOFILE, p); }
