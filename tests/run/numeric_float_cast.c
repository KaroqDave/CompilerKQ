int main(void) {
    int i = -127;
    unsigned int u = 0xffffffffu;
    long long n = -4294967297LL;
    if ((double)i != -127.0 || (double)u != 4294967295.0) return 1;
    if ((long long)(double)n != n || (float)u != 4294967296.0f) return 2;
    double d = -123.875;
    if ((char)d != -123 || (int)d != -123 || (long long)d != -123) return 3;
    float f = 65535.75f;
    if ((unsigned short)f != 65535 || (unsigned long)f != 65535) return 4;
    d = 4294967295.75;
    if ((unsigned int)d != u || (long)d != 4294967295L) return 5;

    // The low bit breaks a halfway tie when rounding above 2^63.
    unsigned long high = 1UL << 63;
    unsigned long halfway = high + 1024;
    if ((unsigned long)(double)halfway != high) return 6;
    ++halfway;
    if ((unsigned long)(double)halfway != high + 2048) return 7;
    halfway = high + (1UL << 39) + 1;
    if ((unsigned long)(float)halfway != high + (1UL << 40)) return 8;
    d = 18446744073709549568.0;
    if ((unsigned long long)d != 0xfffffffffffff800ULL) return 9;
    return 0;
}
