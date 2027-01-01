// expect-error: 6:13: error: cannot modify a const object
struct S { int *link; } s;
int main(void) {
    const struct S *p = &s;
    *p->link = 3;
    p->link = 0;
    return 0;
}
