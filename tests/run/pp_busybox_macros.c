// BusyBox's platform.h installs fallbacks before including glibc.
#ifndef __restrict
#define __restrict
#endif
#ifndef __attribute__
#define __attribute__(x)
#endif
#include <features.h>
#include <sys/sysmacros.h>

unsigned long long device(unsigned *__restrict parts, int unused __attribute__((__unused__))) {
    return makedev(parts[0], parts[1]);
}

int main(void) {
    unsigned parts[] = {259, 12345};
    unsigned long long id = device(parts, 0);
    return major(id) == parts[0] && minor(id) == parts[1];
}
