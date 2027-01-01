// expect-error: 6:9: error: cannot modify a const object
struct S { const int a; int b; };
int main(void) {
    struct S s = {1, 2};
    s.b = 3;
    s.a = 3;
    return 0;
}
