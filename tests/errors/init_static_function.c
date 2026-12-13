// expect-error: 3:16: error: block-scope function cannot be static
int main(void) {
    static int f(void);
    return 0;
}
