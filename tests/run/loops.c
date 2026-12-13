int main(void) {
    int sum = 0, i = 0;
    while (i < 10) {
        sum += i;
        i++;
    }
    if (sum != 45) return 1;
    while (0) return 2;

    int n = 0;
    do n++; while (n < 5);
    if (n != 5) return 3;
    do n = 100; while (0);      // the body runs once whatever the condition
    if (n != 100) return 4;

    sum = 0;
    for (i = 1; i <= 10; i++) sum += i;
    if (sum != 55) return 5;
    for (int k = 10; k > 0; k -= 3) sum++;
    if (sum != 59) return 6;

    i = 0;
    for (; i < 5;) i++;
    if (i != 5) return 7;
    for (;;) {
        if (++i == 9) break;
    }
    if (i != 9) return 8;

    int product = 1;
    for (int a = 1; a <= 3; a++)
        for (int b = 1; b <= 3; b++)
            product += a * b;
    if (product != 37) return 9;

    int count = 0;
    for (int a = 0, b = 10; a < b; a += 2, b -= 1) count++;
    return 100 + count;
}
