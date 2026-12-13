int main(void) {
    int a[6];
    int *begin = a;
    int *end = 6 + begin;
    int *p = begin;
    for (int i = 0; p < end; i++) *p++ = i * i;
    if (p - begin != 6 || begin - p != -6) return 1;
    if (*--p != 25 || *p-- != 25 || *p != 16) return 2;
    if (++p != &a[5] || p[-2] != 9) return 3;
    p -= 3;
    if (p > begin + 2 || p >= end || p <= begin) return 4;
    if (!(p >= a + 2 && p <= a + 2 && p > begin)) return 5;
    p += -1;
    if (*(p - -2) != 9 || p - 1 != begin) return 6;
    if ((*p)++ != 1 || ++*p != 3 || p != &a[1]) return 7;
    int *q = 0;
    if (q || !p || 0 != q || 0 == p) return 8;
    q = p ? p : 0;
    if (!q || *q != 3) return 9;
    return 0;
}
