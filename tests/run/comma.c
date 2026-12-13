int main(void) {
    int a, b, c;
    a = (1, 2, 3);
    if (a != 3) return 1;
    a = 1, b = 2, c = 3;
    if (a + b + c != 6) return 2;
    int i, j, steps = 0;
    for (i = 0, j = 10; i < j; i++, j--)
        steps++;
    if (steps != 5 || i != 5 || j != 5) return 3;
    c = (a = 10, b = a + 1, a + b);
    return c;
}
