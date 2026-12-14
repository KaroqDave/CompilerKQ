#include <stddef.h>
#include <net/ethernet.h>

#define PACKED __attribute__((__packed__))
struct PACKED Header { unsigned long len, alloc; unsigned char flags; char buf[]; };
struct Pair { char tag; int length; } __attribute__((packed));
union PACKED Data { unsigned long word; char bytes[9]; };
struct Outer { char prefix; struct Pair pairs[2]; short tail; };
_Static_assert(sizeof(struct ether_header) == 14, "ethernet header");
_Static_assert(_Alignof(struct ether_header) == 1, "ethernet alignment");
_Static_assert(sizeof(union Data) == 9, "largest member");
_Static_assert(_Alignof(union Data) == 1, "union alignment");
_Static_assert(sizeof(struct Header) == 17, "no tail padding");
_Static_assert(offsetof(struct Header, buf) == 17, "flexible member");
_Static_assert(offsetof(struct Outer, pairs[1].length) == 7, "packed array");
_Static_assert(offsetof(struct Outer, tail) == 12, "normal alignment");

static struct Outer value = {1, {{2, 3}, {4, 5}}, 6};
int main(void) {
    struct Outer copy = value;
    copy.pairs[1].length += 10;
    return copy.pairs[1].length + copy.pairs[0].length + copy.tail;
}
