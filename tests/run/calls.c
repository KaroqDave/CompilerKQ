int zero(void) { return 0; }
int same(int a) { return a; }
int sub(int a, int b) { return a - b; }
int sum3(int a, int b, int c) { return a + b + c; }
int weigh6(int a, int b, int c, int d, int e, int f) {
    return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f;
}

int main(void) {
    if (zero() != 0) return 1;
    if (same(42) != 42) return 2;
    if (sub(10, 3) != 7) return 3;                  // arguments keep their order
    if (sub(3, 10) != -7) return 4;
    if (weigh6(1, 2, 3, 4, 5, 6) != 91) return 5;
    if (weigh6(6, 5, 4, 3, 2, 1) != 56) return 6;

    int x = 4;
    if (sum3(x, x + 1, x * 2) != 17) return 7;
    if (sub(same(9), same(4)) != 5) return 8;       // calls as arguments
    if (sub(sub(20, 5), sub(8, 2)) != 9) return 9;
    if (same(same(same(7))) != 7) return 10;
    if (weigh6(same(1), 2, same(3), x, same(5), x + 2) != 91) return 11;

    // Calls in the middle of an expression that has values waiting.
    if (1 + sub(5, 2) * 2 != 7) return 12;
    if ((x + 1) * same(x + 2) != 30) return 13;
    if ((x + 1) * (same(2) + (x - 1) * same(3)) != 55) return 14;
    if (same(1) + same(2) + same(3) + same(4) != 10) return 15;
    if (sum3(1, 2, 3) - sum3(same(1), sub(4, 2), 3 - zero()) != 0) return 16;

    same(5);                                        // the value may be ignored
    return 100 + sum3(sub(x, 1), sum3(1, 1, 1), same(x) * 2);
}
