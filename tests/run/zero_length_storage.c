#include <stdlib.h>

struct Packet { int count; long data[0]; };

int main(void) {
    struct Packet *p = malloc(sizeof(*p) + 2 * sizeof(long));
    if (!p) return 1;
    p->count = 2;
    long *items = p->data;
    items[0] = 15;
    items[1] = 27;
    long sum = 0;
    for (int i = 0; i < p->count; i++) sum += p->data[i];
    free(p);
    return sum;
}
