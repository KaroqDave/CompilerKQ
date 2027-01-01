#include <stdio.h>

// Any scalar or void result, with loops and switches inside.
#define MAX(a, b) __extension__ ({ __auto_type a_ = (a); __auto_type b_ = (b); a_ > b_ ? a_ : b_; })
#define SWAP(a, b) ({ __typeof__(a) t = a; a = b; b = t; })

static int log_count;

static long sum(const int *v, int n) {
    return 1000 + ({
        long total = 0;
        for (int i = 0; i < n; i++) {
            if (v[i] < 0) continue;
            if (v[i] > 90) break;
            total += v[i];
        }
        total;
    });
}

static const char *name(int n) {
    return ({
        const char *s;
        switch (n) {
        case 0: s = "zero"; break;
        case 1: s = "one"; break;
        default: s = "many";
        }
        s;
    }) + ({ int skip = 0; do skip++; while (skip < n); skip - 1; });
}

int main(void) {
    int v[] = {1, 2, -3, 4, 91, 5}, *p = v;
    printf("%ld %s %s\n", sum(v, 6), name(1), name(2));
    printf("%g %d %ld\n", MAX(1.5, 2), MAX(-3, v[1]), MAX(7L, 'a'));
    printf("%Lg\n", ({ long double x = 1.5L; x * 2; }) + 1);
    __extension__ int a = 3, b = 4;
    __extension__ ({ log_count++; });
    SWAP(a, b);
    printf("%d %d %d\n", a, b, log_count);
    ({ if (a > b) log_count += 5; });
    ({});
    (void)({ while (log_count < 9) log_count++; });
    printf("%d %d\n", log_count, *({ int *q = p + 1; q; }));

    // An initializer still sees the outer variable of the same name.
    __auto_type x = 1.25f;
    {
        const __auto_type x_bits = sizeof x;
        __auto_type y = x * 2;
        __auto_type x = (char)'c';
        __auto_type array = v;
        __auto_type function = sum;
        printf("%g %g %d %d\n", (double)x_bits, (double)y, x, (int)sizeof x);
        printf("%d %ld\n", array[3], function(v, 2));
        _Static_assert(_Generic(array, int *: 1, default: 0), "decayed");
    }
    for (int i = 0; i < 3; i++) {
        if (({ int k = i; for (;;) { if (++k > 2) break; } k; }) == 3 && i == 1) continue;
        printf("%d ", i);
    }
    __auto_type last = __extension__ 5;
    return last;
}
