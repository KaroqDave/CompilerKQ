#include <stddef.h>
#include <stdlib.h>

struct Packet { char tag; long data[]; };
_Static_assert(offsetof(struct Packet, data) == sizeof(struct Packet), "padding");
_Static_assert(offsetof(struct Packet, data[2]) == 24, "element offset");

int main(void) {
    struct Packet *p = malloc(sizeof(*p) + 3 * sizeof(long));
    if (!p) return 1;
    p->tag = 3;
    p->data[2] = 14;
    int result = p->tag * p->data[2];
    free(p);
    return result;
}
