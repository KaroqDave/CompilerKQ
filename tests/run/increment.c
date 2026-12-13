int main(void) {
    int x = 5, y;
    y = x++;
    if (x != 6 || y != 5) return 1;
    y = ++x;
    if (x != 7 || y != 7) return 2;
    y = x--;
    if (x != 6 || y != 7) return 3;
    y = --x;
    if (x != 5 || y != 5) return 4;
    x++;
    ++x;
    x--;
    if (x != 6) return 5;
    y = x++ * 2 + 1;
    if (y != 13 || x != 7) return 6;
    y = -x-- - 1;
    if (y != -8 || x != 6) return 7;
    int n = 0;
    while (n++ < 10)
        ;
    if (n != 11) return 8;
    do x--; while (--n > 5);
    return 100 + x + n;
}
