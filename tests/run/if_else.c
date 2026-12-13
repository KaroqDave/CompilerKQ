int grade(int n) {
    if (n >= 90)
        return 1;
    else if (n >= 70)
        return 2;
    else if (n >= 50)
        return 3;
    else
        return 4;
}

int main(void) {
    if (grade(95) != 1 || grade(75) != 2 || grade(55) != 3 || grade(5) != 4) return 1;

    int r = 0;
    if (1)
        if (0)
            r = 1;
        else
            r = 2;          // belongs to the nearest if
    if (r != 2) return 2;

    if (0) r = 10;
    if (r != 2) return 3;
    if (1) ; else r = 11;
    if (0) { r = 12; } else { r = 3; }
    if (r != 3) return 4;
    if (r) r = r + 1;
    if (!r) r = 99;
    if (r - 4) return 5;
    if (-1) r = 7;          // anything but 0 is true
    return r;
}
