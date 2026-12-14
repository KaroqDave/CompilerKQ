int check(int x) {
    // The local slots at -128 and -132 need different displacement sizes.
    char pad[108];
    long a = x + 1, b = x - 1;
    int c = x + 2;
    pad[0] = 3;
    pad[107] = -2;
    if (a > b && c > a)
        return a * pad[0] + b * pad[107] + c;
    return 0;
}

int main(void) {
    if (check(37) != 81) return 1;
    if (check(-8) != -9) return 2;
    return 0;
}
