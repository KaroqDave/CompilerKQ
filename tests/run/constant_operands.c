int next(int *p) { return (*p)++; }

int main(void) {
    int n = -17;
    // Calls can overwrite both operand registers. Evaluate each exactly once.
    if (next(&n) % 7 != -3 || n != -16) return 1;
    if (next(&n) / -4 != 4 || n != -15) return 2;
    if ((next(&n) < 0) + 1 != 2 || n != -14) return 3;
    if (0x12345678 - (n * 2) != 0x12345694) return 4;
    if ((n ^ -1) != 13) return 5;
    if ((next(&n) & 0) != 0 || n != -13) return 6;
    if ((n + 0xffffffffU) != 0xfffffff2U) return 7;
    if ((n + 0x100000000L) != 0xfffffff3L) return 8;
    return 0;
}
