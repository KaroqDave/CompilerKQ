int main(void) {
    int n = 8193, count = 0;
    char outer[n];
    outer[0] = 42;
    for (int i = 0; i < 5000; ++i) {
        char a[n];
        a[n-1] = outer[0];
        switch (i % 3) {
        case 0: {
            int b[n];
            b[0] = a[n-1];
            count += b[0] == 42;
            continue;
        }
        case 1: {
            int b[n];
            b[0] = a[n-1];
            if (b[0] == 42) break;
            return 1;
        }
        }
        for (long b[n]; ; ) {
            int c[n];
            c[0] = b[0] = a[n-1];
            count += c[0] == 42;
            break;
        }
    }
    if (count != 5000) return 2;
again:
    if (--count == 0) goto done;
    {
        char b[n];
        b[0] = outer[0];
        if (b[0] == 42) goto again;
        return 3;
    }
done:
    return outer[0] != 42;
}
