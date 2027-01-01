// expect-error: 5:10: error: cannot modify a const object
int main(void) {
    int n = 2;
    const int a[n];
    a[0] = 1;
    return 0;
}
