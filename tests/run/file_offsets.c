#include <dirent.h>
#include <stdio.h>
#include <sys/resource.h>

int main(void) {
    DIR *dir = opendir(".");
    if (!dir) return 1;
    struct dirent *entry;
    while ((entry = readdir(dir))) {
        if (entry->d_name[0] == '.' && !entry->d_name[1]) break;
    }
    if (!entry) return 2;
    puts(entry->d_name);
    if (closedir(dir)) return 3;

    struct rlimit limits;
    if (getrlimit(RLIMIT_NOFILE, &limits)) return 4;
    printf("%lu %lu\n", limits.rlim_cur, limits.rlim_max);
    return 0;
}
