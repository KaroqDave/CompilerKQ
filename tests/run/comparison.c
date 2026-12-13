int main(void) {
    int a = 3, b = 5, n = -1;
    // A comparison is an int: 1 when it holds, 0 when it does not.
    if ((a < b) != 1) return 1;
    if ((b < a) != 0) return 2;
    if ((a <= 3) != 1) return 3;
    if ((a >= 4) != 0) return 4;
    if ((a > 2) != 1) return 5;
    if ((a == 3) != 1) return 6;
    if ((a != 3) != 0) return 7;
    if ((a < b) + (a < b) + (a < b) != 3) return 8;
    // Values are signed.
    if (!(n < 0)) return 9;
    if (n > a) return 10;
    if (-2147483647 - 1 >= 0) return 11;
    if (2147483647 <= 0) return 12;
    int same = a == a;
    int count = (1 < 2) + (2 < 3) * 2 + (3 < 3) * 4 + (4 <= 4) * 8;
    if (count != 11) return 13;
    return 100 + same;
}
