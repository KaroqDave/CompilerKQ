#include <linux/bpf.h>

typedef unsigned long long word;
struct command {
    int fd;
    word __attribute__((aligned(8))) key;
    word __attribute__((__aligned__(8))) *next;
};

int main(void) {
    union bpf_attr attr = {.map_fd = 3, .key = 1};
    struct command c = {attr.map_fd, attr.key, &c.key};
    return sizeof(struct command) + c.fd + *c.next;
}
