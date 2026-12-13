int main(void) {
    int x = 1;
    {
        int x = 2;          // hides the outer x
        if (x != 2) return 1;
        {
            int x = 3;
            if (x != 3) return 2;
        }
        if (x != 2) return 3;
        x = 20;
    }
    if (x != 1) return 4;

    int total = 0;
    {
        int a = 5;
        total += a;
    }
    {
        // May reuse the memory of a, but starts with its own value.
        int b = 7;
        total += b;
    }
    if (total != 12) return 5;

    int i = 100;
    for (int i = 0; i < 3; i++) {
        int i = 50;         // the body is one more scope
        total += i;
    }
    if (i != 100 || total != 162) return 6;

    {
        x = x + 10;         // an inner block can change an outer variable
        int x = 0;
        x++;
    }
    if (x != 11) return 7;

    int y = 4, z = y * 2;   // a declarator can use the ones before it
    return y + z;
}
