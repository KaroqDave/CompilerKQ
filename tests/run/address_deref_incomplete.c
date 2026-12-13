struct S;
int main(void) {
    struct S *p = 0;
    void *v = 0;
    if (&*p != p || &*v != v) return 1;
    int a[] = {42};
    return *&*a;
}
