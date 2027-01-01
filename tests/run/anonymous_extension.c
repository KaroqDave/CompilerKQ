#include <stddef.h>
struct Item {
    int tag;
    __extension__ union {
        int number;
        float real;
    };
    __extension__ struct { int low, high; };
    __extension__ long wide;
    __extension__ _Static_assert(1, "a declaration like any other");
};

int main(void) {
    struct Item item = {1, {0}, {2, 3}, 4};
    return item.number + item.high + (int)item.wide - 7 + (offsetof(struct Item, high) != 12);
}
