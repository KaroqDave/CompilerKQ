// expect-error: 6:43: error: incompatible types in conversion
#define _GNU_SOURCE 1
#define _FILE_OFFSET_BITS 64
#include <dirent.h>

struct dirent64 *wrong(DIR *dir) { return readdir(dir); }
