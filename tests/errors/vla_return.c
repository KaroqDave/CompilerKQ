// expect-error: 3:11: error: variably modified function result
int f(int n) {
    int (*g(void))[n];
    return 0;
}
