#include <stdio.h>
typedef struct __attribute__((aligned(64))) threads_pending {
    unsigned long value;
} threads_pending;

char first = 'a';
threads_pending initial[] = {{1}, {2}};
char gap;
threads_pending io_threads_pending[128];

int main(void) {
    threads_pending *p = io_threads_pending;
    p[1].value = initial[1].value;
    printf("%zu %zu %ld %lu %lu %lu\n", sizeof(*p), _Alignof(threads_pending),
           (char *)&p[1] - (char *)p, (unsigned long)p % 64,
           (unsigned long)initial % 64, p[1].value);
}
