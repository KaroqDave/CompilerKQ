#define _GNU_SOURCE 1
#define _FILE_OFFSET_BITS 64
#include <dirent.h>
#include <sys/resource.h>

#if defined(readdir) || defined(getrlimit)
#error redirects must preserve the C names
#endif

// The two prototypes share an ELF symbol but use distinct struct tags.
static struct dirent *(*next_entry)(DIR *) = readdir;
static struct dirent64 *(*next_large)(DIR *) = readdir64;

int main(void) {
    DIR *dir = opendir(".");
    if (!dir) return 1;
    struct dirent *entry = next_entry(dir);
    if (!entry || !entry->d_name[0]) return 2;
    rewinddir(dir);
    struct dirent64 *large = next_large(dir);
    if (!large || !large->d_name[0] || closedir(dir)) return 3;

    struct rlimit limits;
    struct rlimit64 wide;
    if (getrlimit(RLIMIT_NOFILE, &limits) || getrlimit64(RLIMIT_NOFILE, &wide)) return 4;
    return limits.rlim_cur != wide.rlim_cur || limits.rlim_max != wide.rlim_max;
}
