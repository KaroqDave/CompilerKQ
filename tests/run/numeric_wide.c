int main(void) {
    unsigned int u = 0xffffffffu;
    if (u <= 1u || (u < 2u) + (u >= 1u) != 1) return 1;
    if ((u >> 31) != 1 || u / 3 != 1431655765u || u % 4 != 3) return 2;
    if ((long)u != 4294967295L || u + -1L != 4294967294L) return 3;

    unsigned long top = 1UL << 63;
    unsigned long n = top | 9UL;
    if (n <= 8UL || !(n > top) || n < top || (n >= top) != 1) return 4;
    if (n / 2 != (1UL << 62) + 4 || n % 16 != 9 || n >> 63 != 1) return 5;
    if ((~n & top) || (n ^ top) != 9 || (n * 3) != top + 27) return 6;
    long long s = -8589934597LL;
    if (s / 3 != -2863311532LL || s % 3 != -1) return 7;
    if (s >> 32 != -3 || -s != 8589934597LL || s >= -1L) return 8;
    if ((unsigned long)s + 8589934597UL != 0) return 9;
    unsigned long long wrap = 0xffffffffffffffffULL;
    if (++wrap != 0 || wrap-- != 0 || wrap != ~0ULL) return 10;
    return 0;
}
