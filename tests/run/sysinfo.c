#include <stddef.h>
#include <stdio.h>
#include <sys/sysinfo.h>

#define OFFSET(field) offsetof(struct sysinfo, field)

int main(void) {
    struct sysinfo info;
    printf("%zu %zu %zu %zu %zu %zu %zu %zu %zu %zu\n",
           sizeof info, _Alignof(struct sysinfo), OFFSET(loads), OFFSET(totalram),
           OFFSET(procs), OFFSET(totalhigh), OFFSET(freehigh), OFFSET(mem_unit),
           OFFSET(_f), sizeof info._f);
    if (sysinfo(&info)) return 1;
    return !info.totalram || !info.mem_unit;
}
