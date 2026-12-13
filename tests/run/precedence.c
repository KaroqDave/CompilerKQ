int main(void) {
    if (2 + 3 * 4 != 14) return 1;
    if ((2 + 3) * 4 != 20) return 2;
    if (10 - 4 - 3 != 3) return 3;        // left to right
    if (100 / 10 / 5 != 2) return 4;
    if (100 / 10 * 5 != 50) return 5;
    if (7 - 2 * 3 + 1 != 2) return 6;
    if (1 << 2 + 1 != 8) return 7;        // + before <<
    if ((1 | 2 & 3 ^ 4) != 7) return 8;   // & before ^ before |
    if ((6 & 3 == 3) != 0) return 9;      // == before &
    if ((1 < 2 == 1) != 1) return 10;     // < before ==
    if ((1 + 1 < 3) != 1) return 11;
    if ((0 || 1 && 0) != 0) return 12;    // && before ||
    if ((1 || 0 && 0) != 1) return 13;
    if (-2 * -3 != 6) return 14;
    if (~1 + 1 != -1) return 15;          // unary before binary
    if (!0 + 1 != 2) return 16;
    if (20 % 7 * 2 != 12) return 17;
    if ((1 ? 2 : 0 ? 3 : 4) != 2) return 18;
    if ((0 ? 2 : 0 ? 3 : 4) != 4) return 19;
    int x;
    x = 1, 2;                             // = before ,
    if (x != 1) return 20;
    x = 2 > 1 ? 10 : 20;                  // ?: before =
    if (x != 10) return 21;
    return 0;
}
