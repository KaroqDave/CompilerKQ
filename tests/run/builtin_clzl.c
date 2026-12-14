_Static_assert(__builtin_clzl(1) == 63, "low bit");
_Static_assert(__builtin_clzl(1UL << 63) == 0, "high bit");
_Static_assert(__builtin_clzl(-1) == 0, "unsigned long conversion");
_Static_assert(_Generic(__builtin_clzl(1UL), int: 1, default: 0), "int result");

static int exponent(unsigned long size) {
    return 8 * sizeof(long) - __builtin_clzl(size - 1);
}

int main(void) {
    unsigned long n = 1;
    for (int i = 0; i < 64; ++i) {
        if (__builtin_clzl(n) != 63 - i) return 1;
        if (exponent(n + 1) != i + 1) return 2;
        if (i && exponent(n) != i) return 3;
        n <<= 1;
    }
    unsigned int u = ~0U;
    int s = -1;
    if (__builtin_clzl(u) != 32 || __builtin_clzl(s) != 0) return 4;
    return __builtin_clzl(u++) != 32 || u != 0;
}
