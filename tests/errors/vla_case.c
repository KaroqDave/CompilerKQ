// expect-error: 5:5: error: switch jumps into the scope of a variable length array
int f(int n) {
    switch (n) {
    int a[n];
    case 1: return sizeof a;
    }
    return 0;
}
