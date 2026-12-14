#include <stdio.h>
struct Header {
    unsigned short tag;
    unsigned length __attribute__((packed));
    char payload[3] __attribute__((aligned(sizeof(long))));
};
struct Header headers[2];
int main(void) {
    unsigned x __attribute__((aligned(16))) = 17;
    struct Header *p = headers + 1;
    p->tag = 11;
    p->length = 0xff123456;
    p->payload[0] = 42;
    p->length += x;
    printf("%zu %zu %ld %ld %u %u %d %lu\n", sizeof(*p), _Alignof(struct Header),
        (char *)&p->length - (char *)p, p->payload - (char *)p,
        p->tag, p->length, p->payload[0], (unsigned long)&x % 16);
}
