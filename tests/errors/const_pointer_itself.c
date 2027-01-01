// expect-error: 6:6: error: cannot modify a const object
int main(void) {
    int x = 1;
    int *const p = &x;
    *p = 2;
    p++;
    return 0;
}
