// expect-error: 5:12: error: cannot modify a const object
struct S { int a[2]; };
int main(void) {
    const struct S s = {{1, 2}};
    s.a[1] = 3;
    return 0;
}
