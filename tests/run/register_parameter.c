int add(register int, register const int *);
int apply(int (register int, const int *), int *);

int add(register int n, register const int *p) {
    return n + *p;
}

int apply(int (*fn)(register int, const int *), int *p) {
    return fn(17, p);
}

int main(void) {
    int x = 25;
    return apply(add, &x);
}
