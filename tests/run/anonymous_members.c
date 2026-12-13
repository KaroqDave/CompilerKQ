#include <stddef.h>
struct Item {
    char kind;
    union {
        long number;
        struct { int low; int high; };
    };
    int end;
};

_Static_assert(offsetof(struct Item, high) == 12, "nested offset");
struct Item item = {.kind = 3, .low = 5, 6, 7};

int main(void) {
    struct Item *p = &item;
    struct Item other = {.number = 18, .end = 3};
    p->high += other.end;
    return p->kind + item.low + item.high + item.end + other.number;
}
