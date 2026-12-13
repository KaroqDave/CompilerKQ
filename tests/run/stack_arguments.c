// The first six arguments travel in registers, the rest on the stack.
int weigh7(int a, int b, int c, int d, int e, int f, int g) {
    return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f + 7 * g;
}

int weigh8(int a, int b, int c, int d, int e, int f, int g, int h) {
    return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f + 7 * g + 8 * h;
}

int last10(int a, int b, int c, int d, int e, int f, int g, int h, int i, int j) {
    g += 1;                 // a stack argument is a variable too
    j = j * 2;
    return g * 100 + h * 10 + i + j;
}

int same(int a) { return a; }

int main(void) {
    if (weigh7(1, 2, 3, 4, 5, 6, 7) != 140) return 1;
    if (weigh8(1, 2, 3, 4, 5, 6, 7, 8) != 204) return 2;
    if (weigh8(8, 7, 6, 5, 4, 3, 2, 1) != 120) return 3;
    if (last10(0, 0, 0, 0, 0, 0, 1, 2, 3, 4) != 231) return 4;

    int x = 3;
    if (weigh8(same(1), x - 1, 3, same(4), 5, x * 2, same(7), x + 5) != 204) return 5;
    // With values waiting, and with an odd and an even number of them.
    if (1 + weigh7(1, 2, 3, 4, 5, 6, 7) != 141) return 6;
    if ((x + 1) * weigh7(1, 1, 1, 1, 1, 1, same(1)) != 112) return 7;
    if ((x + 1) * ((x + 2) + weigh8(1, 1, 1, 1, 1, 1, 1, same(1))) != 164) return 8;
    // A call with stack arguments as a stack argument.
    if (weigh7(0, 0, 0, 0, 0, 0, weigh8(0, 0, 0, 0, 0, 0, 1, 1)) != 105) return 9;
    if (weigh8(0, 0, 0, 0, 0, 0, weigh7(0, 0, 0, 0, 0, 0, 1), weigh7(1, 0, 0, 0, 0, 0, same(0))) != 57)
        return 10;
    return 0;
}
