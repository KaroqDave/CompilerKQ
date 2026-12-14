// expect-error: 4:20: error: variably modified record member
int f(int n) {
    typedef int Row[n];
    struct S { Row data; };
    return 0;
}
