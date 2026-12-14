static long double widen(long double x) { return x; }

int main(void) {
    unsigned long long big = ~0ULL;
    long long low = -9223372036854775807LL - 1;
    unsigned u = ~0u;
    if ((unsigned long long)widen(big) != big || (long long)widen(low) != low) return 1;
    if (widen(u) != 4294967295.0L || (unsigned)widen(u) != u) return 2;
    if ((long)widen(-4294967296.75L) != -4294967296L) return 3;
    if ((signed char)widen(-97.5L) != -97 || (short)widen(30000.875L) != 30000) return 4;
    if (widen((signed char)-7) != -7 || widen((unsigned short)65000) != 65000) return 5;
    if (widen(-1.25f) + widen(0.5) != -0.75L) return 6;
    // Rounding through double first would lose the low bit and round down.
    if ((float)widen(0x1.0000010000000002p0L) != 0x1.000002p0f) return 7;
    if ((double)widen(0x1.0000000000000802p0L) != 0x1.0000000000001p0) return 8;
    int n = 7;
    n *= widen(-1.25L);
    struct bits { unsigned a:7; unsigned b:5; } bits = {18, 19};
    bits.a += widen(1.5L);
    return n != -8 || bits.a != 19 || bits.b != 19;
}
