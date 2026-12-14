static int calls;
static int unused(void);
void prototype(int a[unused()]);
typedef void (*Callback)(int a[unused()]);
static int bound(int n) { calls++; return n; }
static int sum(int n, int a[bound(n)]);
static int sum(int n, int a[bound(n)]) {
    return a[0] + a[n - 1];
}
static int last(int *n, int a[sizeof(int[*n]) / sizeof(int)]) {
    return a[*n - 1];
}
int main(void) {
    int a[3] = {19, 0, 23};
    int n = 3;
    if (last(&n, a) != 23) return 2;
    if (calls || sum(3, a) != 42) return 1;
    return calls != 1;
}
