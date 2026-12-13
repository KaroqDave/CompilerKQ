int main(void) {
    int n = 0;
    // The right side runs only when the left side does not decide.
    0 && (n = 1);
    if (n != 0) return 1;
    1 || (n = 2);
    if (n != 0) return 2;
    1 && (n = 3);
    if (n != 3) return 3;
    0 || (n = 4);
    if (n != 4) return 4;

    // The result is 0 or 1, whatever the operands were.
    if ((5 && 7) != 1) return 5;
    if ((5 && 0) != 0) return 6;
    if ((0 || 9) != 1) return 7;
    if ((0 || 0) != 0) return 8;
    if (!5 != 0) return 9;
    if (!0 != 1) return 10;
    if (!!7 != 1) return 11;

    int a = 1, b = 0, c = 1;
    if (a && b || c) n = 10; else return 12;
    if (!(a || b)) return 13;
    if (!(a && c)) return 14;
    if (!a || !c) return 15;
    if ((a && b) || (b && c)) return 16;
    if (!(b || (a && c))) return 17;
    int v = a && b || !b && c;
    if (v != 1) return 18;
    v = (a || b) && (b || !c);
    if (v != 0) return 19;
    v = a && (b || c) && !b;
    if (v != 1) return 20;
    while (a && n > 0 || b) n--;
    return n;
}
