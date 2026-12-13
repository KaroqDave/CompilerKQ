int main(void) {
    int (*f)(void) = 0;
    {
        int f(void);
        extern int f(void);
        if (f() != 8) return 1;
    }
    return f != 0;
}
int f(void) { return 8; }
