#include <stddef.h>
#include <stdio.h>

#define likely(x) __builtin_expect(!!(x), 1)
#define same(a, b) __builtin_types_compatible_p(a, b)
#define MAGNITUDE(x) __builtin_choose_expr(same(__typeof__(x), double), real(x), whole(x))

static int effects;
static double real(double x) { return x < 0 ? -x : x; }
static int whole(int x) { return x < 0 ? -x : x; }
int missing(void);

static int kind(int n) {
    switch (n) {
    case 0: return 10;
    case 1: return 20;
    }
    __builtin_unreachable();
}

static int inner(char *outer) {
    char *frame = __builtin_frame_address(0);
    return frame < outer && __builtin_return_address(0) != NULL;
}

int main(void) {
    int n = 4, *p = &n;
    if (likely(n == 4)) effects++;
    _Static_assert(_Generic(__builtin_expect(n, 1), long: 1, default: 0), "expect has type long");
    printf("%d %d\n", effects, kind(1));

    // The operand of __builtin_constant_p is not evaluated.
    printf("%d %d %d %d %d\n", __builtin_constant_p(3 * 4), __builtin_constant_p(effects++),
           __builtin_constant_p("text"), __builtin_constant_p(1.5), __builtin_constant_p(missing()));
    enum { FOLDED = __builtin_constant_p(7) ? 7 : 1 };

    _Static_assert(same(int[], int[5]) && same(const int, int) && !same(int, long), "types");
    _Static_assert(!same(char *, const int *) && !same(long, long long), "types");
    printf("%g %d\n", MAGNITUDE(-2.5), MAGNITUDE(-3));
    __builtin_choose_expr(1, n, missing()) = 9;
    _Static_assert(sizeof(__builtin_choose_expr(0, 1, (char)1)) == 1, "no promotion");

    __builtin_prefetch(p);
    __builtin_prefetch(p++, 1, 3);
    printf("%d %d %d\n", n, p == &n + 1, *(int *)__builtin_assume_aligned(p - 1, 4));
    printf("%d\n", __builtin_object_size((effects++, p), 2) == 0);
    printf("%d\n", inner(__builtin_frame_address(0)));
    if (effects != 1) __builtin_trap();
    return FOLDED;
}
