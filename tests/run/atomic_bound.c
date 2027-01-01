int main(void) {
    _Atomic int n = 3;
    int a[n];
    a[n - 1] = sizeof a;
    return a[2];
}
