// expect-error: 4:7: error: the left side of an assignment must be a variable
int f(int n) {
    int a[n], b[n];
    a = b;
    return 0;
}
