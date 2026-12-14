static int inc(int x) { return x + 1; }
static int apply(int (*f)(int)) { return f(41); }
int main(void) {
    void *p = inc;
    int (*fp)(int) = p;
    return apply((void *)fp);
}
