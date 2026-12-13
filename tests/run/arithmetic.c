int main(void) {
    int a = 17, b = 5;
    if (a + b != 22) return 1;
    if (a - b != 12) return 2;
    if (a * b != 85) return 3;
    if (a / b != 3) return 4;
    if (a % b != 2) return 5;
    // Division truncates toward zero, and the remainder takes the sign of
    // the dividend.
    if (-a / b != -3) return 6;
    if (-a % b != -2) return 7;
    if (a / -b != -3) return 8;
    if (a % -b != 2) return 9;
    if (-a / -b != 3) return 10;
    if (b - a != -12) return 11;
    if (-a * b != -85) return 12;
    if (- -a != 17) return 13;
    if (+a != 17) return 14;
    if (-(a + b) != -22) return 15;
    if (a * 0 != 0) return 16;
    if (0 - a != -a) return 17;
    return 0;
}
