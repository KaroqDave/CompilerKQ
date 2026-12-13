struct Packed {
    unsigned long low : 17;
    signed long middle : 40;
    unsigned long high : 7;
    unsigned long full : 64;
};

int main(void) {
    struct Packed s;
    s.low = 100001;
    s.high = 111;
    s.middle = -109951162777L;
    s.full = ~0UL;
    if ((long)s.middle != -109951162777L || (long)s.high != 111L) return 1;
    if ((s.middle += 4294967296L) != -105656195481L) return 2;
    if (s.middle++ != -105656195481L || s.middle != -105656195480L) return 3;
    if ((s.high += 31) != 14 || s.high != 14 || s.low != 100001) return 4;
    if (s.middle != -105656195480L || s.full != ~0UL) return 5;
    if (++s.full || s.full || s.high != 14) return 6;
    return 0;
}
