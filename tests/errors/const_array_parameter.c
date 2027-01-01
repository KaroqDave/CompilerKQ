// expect-error: 4:12: error: cannot modify a const object
int f(int a[const 2]) {
    a[0] = 1;
    return ++a != 0;
}
int main(void) { return 0; }
