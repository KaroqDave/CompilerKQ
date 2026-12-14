// expect-error: 3:42: error: cannot initialize a flexible array member
int main(void) {
    struct S { int n; int a[]; } s = {1, {2}};
}
