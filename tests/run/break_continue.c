int main(void) {
    int i, sum = 0;
    for (i = 0; i < 10; i++) {
        if (i == 3) continue;       // still runs i++
        if (i == 7) break;
        sum += i;
    }
    if (sum != 18 || i != 7) return 1;

    i = 0;
    sum = 0;
    while (i < 10) {
        i++;
        if (i % 2) continue;
        sum += i;
    }
    if (sum != 30) return 2;

    i = 0;
    sum = 0;
    do {
        i++;
        if (i < 5) continue;        // goes to the condition, not to the top
        sum += i;
    } while (i < 8);
    if (sum != 26) return 3;

    // break and continue belong to the innermost loop.
    int outer = 0, inner = 0;
    for (int a = 0; a < 5; a++) {
        for (int b = 0; b < 5; b++) {
            if (b == 2) break;
            inner++;
        }
        if (a == 1) continue;
        outer++;
    }
    if (inner != 10 || outer != 4) return 4;

    while (1) {
        while (1) break;
        break;
    }
    return 0;
}
