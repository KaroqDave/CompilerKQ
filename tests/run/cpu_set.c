#define _GNU_SOURCE
#include <sched.h>

int main(void) {
    cpu_set_t set;
    CPU_ZERO(&set);
    int i = 63;
    _Static_assert(_Generic(CPU_SET(0, &set), unsigned long: 1, default: 0), "mask type");
    unsigned long mask = CPU_SET(i++, &set);
    if (i != 64 || mask != 1UL << 63) return 1;
    CPU_SET(i, &set);
    CPU_SET(CPU_SETSIZE - 1, &set);
    if (!CPU_ISSET(63, &set) || !CPU_ISSET(64, &set)) return 2;
    if (CPU_SET(CPU_SETSIZE, &set) || CPU_ISSET(-1, &set)) return 3;
    CPU_CLR(63, &set);
    if (CPU_ISSET(63, &set) || !CPU_ISSET(CPU_SETSIZE - 1, &set)) return 4;
    return CPU_COUNT(&set) != 2;
}
