int main(void) {
    int a = 0x5A, b = 0x0F;
    if ((a & b) != 0x0A) return 1;
    if ((a | b) != 0x5F) return 2;
    if ((a ^ b) != 0x55) return 3;
    if (~a != -91) return 4;
    if (~0 != -1) return 5;
    if (1 << 10 != 1024) return 6;
    if (1024 >> 3 != 128) return 7;
    if (a << 0 != a) return 8;
    // Shifting a negative number right keeps its sign with gcc.
    if (-16 >> 2 != -4) return 9;
    if (-1 >> 20 != -1) return 10;
    int n = 3;
    if (1 << n != 8) return 11;
    if (200 >> n != 25) return 12;
    if ((a & ~b) != 0x50) return 13;
    if ((0x7fffffff & 0xff) != 255) return 14;
    return 0;
}
