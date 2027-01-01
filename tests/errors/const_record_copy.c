// expect-error: 5:7: error: cannot assign to a record with a const member
struct S { struct { const int n; int m; } inner[1]; int k; };
int main(void) {
    struct S a = {{{1, 2}}, 3}, b = a;
    a = b;
    return 0;
}
