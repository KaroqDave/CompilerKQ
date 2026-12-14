#include <stddef.h>
#include <stdio.h>

// A zero-length member can raise alignment or start in tail padding.
struct Header { char tag; long data[0]; };
struct Padded { long id; char tag; char end[sizeof(int) - 4]; };
struct Row { short n; int cells[0][3]; };
struct Container { char c; struct Header headers[2]; };

int main(void) {
    struct Header h = {42};
    struct Padded p = {.tag = 7};
    printf("%zu %zu %zu %zu %zu %zu\n", sizeof h, _Alignof(struct Header),
           offsetof(struct Header, data), sizeof h.data, sizeof h.data[0],
           offsetof(struct Container, headers[1].data));
    printf("%zu %zu %zu %zu %zu\n", sizeof p, _Alignof(struct Padded),
           offsetof(struct Padded, end), sizeof p.end, sizeof(struct Row));
    return h.tag + p.tag;
}
