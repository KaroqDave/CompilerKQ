// expect-error: 6:7: error: cannot assign to a record with a const member
// gcc and clang count unnamed bit-fields as members here.
struct S { int a; const int : 3; };
int main(void) {
    struct S s = {1};
    s = s;
    return 0;
}
