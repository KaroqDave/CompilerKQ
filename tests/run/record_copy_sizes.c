// Records are copied with plain moves up to 64 bytes and with rep movsb
// above that. Copy every tail length on both sides of the limit and check
// the neighbouring bytes. The last record ends at an unreadable page.
#define _DEFAULT_SOURCE
#include <stdarg.h>
#include <stdio.h>
#include <sys/mman.h>

#define SIZES(X) \
    X(1) X(2) X(3) X(4) X(5) X(6) X(7) X(8) X(9) X(10) X(11) X(12) X(13) \
    X(14) X(15) X(16) X(17) X(18) X(19) X(20) X(21) X(22) X(23) X(24) \
    X(25) X(31) X(32) X(33) X(39) X(40) X(47) X(48) X(55) X(56) X(57) \
    X(58) X(59) X(60) X(61) X(62) X(63) X(64) X(65) X(66) X(71) X(72) \
    X(127) X(128) X(129)

static int failures;
static unsigned char *page_end;

static void fill(unsigned char *p, int n, int seed) {
    for (int i = 0; i < n; i++) p[i] = seed + i * 7;
}

static void check(const unsigned char *p, int n, int seed, int line) {
    for (int i = 0; i < n; i++) {
        if (p[i] != (unsigned char)(seed + i * 7)) {
            printf("size %d byte %d line %d\n", n, i, line);
            failures++;
            return;
        }
    }
}

#define DEFINE(N) \
    struct R##N { unsigned char b[N]; }; \
    struct G##N { unsigned char before; struct R##N r; unsigned char after; }; \
    static struct R##N pass##N(int a, struct R##N r, int b) { \
        check(r.b, N, a, __LINE__); \
        if (b != a + 1) failures++; \
        r.b[N - 1] ^= 255; \
        r.b[N - 1] ^= 255; \
        return r; \
    } \
    static void variadic##N(int count, ...) { \
        va_list list, copy; \
        va_start(list, count); \
        va_copy(copy, list); \
        for (int i = 0; i < count; i++) { \
            struct R##N r = va_arg(list, struct R##N); \
            check(r.b, N, i, __LINE__); \
        } \
        struct R##N first = va_arg(copy, struct R##N); \
        check(first.b, N, 0, __LINE__); \
        va_end(copy); \
        va_end(list); \
    } \
    static void test##N(void) { \
        struct G##N from, to; \
        struct R##N many[8]; \
        fill(from.r.b, N, 3); \
        to.before = 0xA5; \
        to.after = 0x5A; \
        /* The result of an assignment must survive the copy. */ \
        if ((to.r = from.r).b[N - 1] != from.r.b[N - 1]) failures++; \
        check(to.r.b, N, 3, __LINE__); \
        to.r = to.r; \
        check(to.r.b, N, 3, __LINE__); \
        to.r = pass##N(3, from.r, 4); \
        check(to.r.b, N, 3, __LINE__); \
        if (to.before != 0xA5 || to.after != 0x5A) failures++; \
        for (int i = 0; i < 8; i++) fill(many[i].b, N, i); \
        variadic##N(8, many[0], many[1], many[2], many[3], many[4], many[5], \
                    many[6], many[7]); \
        struct R##N *last = (struct R##N *)(page_end - N); \
        fill(last->b, N, 9); \
        to.r = *last; \
        check(to.r.b, N, 9, __LINE__); \
        to.r = pass##N(9, *last, 10); \
        *last = to.r; \
        check(last->b, N, 9, __LINE__); \
    }

SIZES(DEFINE)

int main(void) {
    unsigned char *pages = mmap(0, 8192, PROT_READ | PROT_WRITE,
                                MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (pages == MAP_FAILED || mprotect(pages + 4096, 4096, PROT_NONE)) return 1;
    page_end = pages + 4096;
#define RUN(N) test##N();
    SIZES(RUN)
    printf("%d failures\n", failures);
    return failures ? 2 : 42;
}
