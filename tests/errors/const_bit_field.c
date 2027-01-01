// expect-error: 5:9: error: cannot modify a const object
struct S { const int a : 3; };
int main(void) {
    struct S s = {1};
    s.a = 2;
    return 0;
}
