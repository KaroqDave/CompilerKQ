int id(int a) { return a; }

int main(void) {
    int a = 2, b = 3, c = 5, d = 7;
    // Both sides of each operator need computing, so values wait on the stack.
    if ((a + b) * (c + d) != 60) return 1;
    if ((a + b) * (c + d) - (a * b) * (c - d) != 72) return 2;
    if (((a + b) * (c + d)) / ((d - c) * (b - a) + 1) != 20) return 3;
    if ((a + b) - ((c + d) - ((a + c) - (b + d))) != -10) return 4;
    if ((a * b + c * d) * (a * c + b * d) - (a * d + b * c) * (a + b + c + d) != 778) return 5;
    if (((a + b) << (b - a)) + ((c + d) >> (b - a)) != 16) return 6;
    if (((a < b) + (c < d)) * ((a > b) + (c != d)) != 2) return 7;
    if ((a + id(b)) * (id(c) + d) != 60) return 8;
    if ((a + b) * ((c + d) * ((a + c) * (id(b) + id(d)))) != 4200) return 9;
    if ((a + b) % (c - a) + (c * d) % (a + b + 1) != 7) return 10;
    return ((a + b) * (c + d)) % ((a + c) * (b + d));
}
