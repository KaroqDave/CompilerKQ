int pick(int n) {
    return n < 0 ? 1 : n == 0 ? 2 : n < 10 ? 3 : 4;
}

int main(void) {
    if (pick(-5) != 1) return 1;
    if (pick(0) != 2) return 2;
    if (pick(7) != 3) return 3;
    if (pick(70) != 4) return 4;

    // Only the chosen side runs.
    int x = 0, y = 0;
    1 ? (x = 1) : (y = 1);
    0 ? (x = 2) : (y = 2);
    if (x != 1 || y != 2) return 5;

    int a = 5, b = 9;
    int max = a > b ? a : b;
    int min = a > b ? b : a;
    if (max != 9 || min != 5) return 6;
    if ((a ? b, 3 : 4) != 3) return 7;
    if ((1 ? 0 ? 5 : 6 : 7) != 6) return 8;
    return (a < b ? a : b) + (a > b ? 100 : 20);
}
