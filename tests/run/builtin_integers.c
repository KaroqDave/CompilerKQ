#include <limits.h>
#include <stdio.h>

static unsigned long long next(void) {
    static unsigned long long state = 88172645463325252ull;
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    return state;
}

#define SHOW(x) printf("%lld ", (long long)(x))

static void bits(unsigned long long n) {
    unsigned low = n;
    SHOW(__builtin_popcount(n)); SHOW(__builtin_popcountl(n)); SHOW(__builtin_popcountll(n));
    SHOW(__builtin_parity(n)); SHOW(__builtin_parityl(n)); SHOW(__builtin_parityll(n));
    SHOW(__builtin_ffs(n)); SHOW(__builtin_ffsl(n)); SHOW(__builtin_ffsll(n));
    if (low) { SHOW(__builtin_clz(n)); SHOW(__builtin_ctz(n)); }
    if (n) { SHOW(__builtin_clzll(n)); SHOW(__builtin_ctzll(n)); SHOW(__builtin_ctzl(n)); SHOW(__builtin_clzl(n)); }
    puts("");
}

#define INTEGERS(M) M(signed char) M(unsigned char) M(short) M(unsigned short) \
    M(int) M(unsigned) M(long) M(unsigned long) M(unsigned long long)
#define CHECK(T) { \
    T r; \
    SHOW(__builtin_add_overflow(a, b, &r)); SHOW(r); \
    SHOW(__builtin_sub_overflow(a, b, &r)); SHOW(r); \
    SHOW(__builtin_mul_overflow(a, b, &r)); SHOW(r); \
}
#define PAIR(A, B) { A a = x; B b = y; INTEGERS(CHECK) puts(""); }

static void overflows(unsigned long long x, unsigned long long y) {
    PAIR(long long, long long)
    PAIR(unsigned long, unsigned long)
    PAIR(long, unsigned long)
    PAIR(unsigned long, int)
    PAIR(int, unsigned)
    PAIR(signed char, unsigned short)
    PAIR(unsigned, unsigned)
}

static int fits(long a, long b) {
    long n;
    unsigned u;
    int i;
    unsigned long ul;
    return __builtin_saddl_overflow(a, b, &n) + 2 * __builtin_uadd_overflow(a, b, &u)
        + 4 * __builtin_smul_overflow(a, b, &i) + 8 * __builtin_umull_overflow(a, b, &ul)
        + 16 * __builtin_ssub_overflow(a, b, &i) + (i > 0) + (n > 0) + (ul > u);
}

int main(void) {
    unsigned long long edges[] = {
        0, 1, 2, -1, -2, 0x7f, 0x80, 0xff, 0x7fff, 0x8000, INT_MAX, INT_MIN, UINT_MAX,
        1ull << 32, LLONG_MAX, LLONG_MIN, 0xb504f334, 3037000500,
    };
    int count = sizeof edges / sizeof *edges;
    for (int i = 0; i < count; i++) {
        bits(edges[i]);
        for (int k = 0; k < count; k++) overflows(edges[i], edges[k]);
    }
    for (int i = 0; i < 200; i++) {
        unsigned long long a = next() >> (next() & 63), b = next() >> (next() & 63);
        bits(a);
        overflows(a, b);
        SHOW(fits(a, b));
    }
    static const int folded[] = {
        __builtin_popcount(255), __builtin_clz(1), __builtin_ctzll(1ull << 40), __builtin_ffs(0),
        __builtin_ffsl(12), __builtin_parity(7), __builtin_popcountll(-1),
    };
    for (int i = 0; i < 7; i++) SHOW(folded[i]);
    return 0;
}
