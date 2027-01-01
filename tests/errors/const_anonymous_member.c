// expect-error: 5:9: error: cannot modify a const object
struct S { struct { int a; } const; };
int main(void) {
    struct S s = {{1}};
    s.a = 2;
    return 0;
}
