// expect-error: 3:10: error: goto enters the scope of a variable length array
int f(int n) {
    goto inside;
    int a[n];
inside:
    return sizeof a;
}
