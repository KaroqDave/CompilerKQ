#include <stddef.h>
#include <sys/epoll.h>
#include <unistd.h>

_Static_assert(sizeof(struct epoll_event) == 12, "event stride");
_Static_assert(_Alignof(struct epoll_event) == 1, "event alignment");
_Static_assert(offsetof(struct epoll_event, events) == 0, "events");
_Static_assert(offsetof(struct epoll_event, data) == 4, "data");

int main(void) {
    int ep = epoll_create1(EPOLL_CLOEXEC);
    int pipes[2][2];
    struct epoll_event ready[2];
    unsigned long tag = 0xabcdef0123456780UL;
    if (ep < 0) return 1;
    for (int i = 0; i < 2; ++i) {
        if (pipe(pipes[i])) return 2;
        struct epoll_event event = {.events = EPOLLIN, .data.u64 = tag + i};
        if (epoll_ctl(ep, EPOLL_CTL_ADD, pipes[i][0], &event)) return 3;
        if (write(pipes[i][1], "x", 1) != 1) return 4;
    }
    if (epoll_wait(ep, ready, 2, 1000) != 2) return 5;
    int seen = 0;
    for (int i = 0; i < 2; ++i) {
        if (!(ready[i].events & EPOLLIN)) return 6;
        unsigned long index = ready[i].data.u64 - tag;
        if (index >= 2) return 7;
        seen |= 1 << index;
    }
    for (int i = 0; i < 2; ++i) {
        close(pipes[i][0]);
        close(pipes[i][1]);
    }
    close(ep);
    return seen != 3;
}
