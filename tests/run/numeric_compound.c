double values[2];

int main(void) {
    float f = 16777216.0f;
    if (f + 1.0f != f || f + 1.0 != 16777217.0) return 1;
    f = 1.5f;
    if (f++ != 1.5f || f != 2.5f || --f != 1.5f) return 2;
    if ((f *= 3) != 4.5f || (f /= 2.0) != 2.25f) return 3;
    if ((f -= 1.25f) != 1 || -f != -1.0) return 4;
    double d = -12.75;
    if (d-- != -12.75 || ++d != -12.75 || d * 4 / 3 != -17) return 5;
    int i = -3;
    if ((i += 2.75) != 0 || i) return 6;
    values[0] = 1.25;
    if ((values[i++] += d / 3) != -3.0 || i != 1 || values[0] != -3.0) return 7;
    unsigned long top = 1UL << 63;
    unsigned long large = top;
    if ((large += 4096.0) != top + 4096 || large != top + 4096) return 8;
    if ((large /= 2.0) != (top >> 1) + 2048) return 9;
    if ((large >>= 61) != 2 || (large <<= 40) != (2UL << 40)) return 10;
    return 0;
}
