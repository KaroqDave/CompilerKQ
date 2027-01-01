// expect-error: 6:8: error: cannot modify a const object
int main(void) {
    int x = 1;
    const int *p = &x;
    p++;
    *p = 2;
    return 0;
}
