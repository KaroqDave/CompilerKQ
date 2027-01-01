// expect-error: 4:5: error: '__attribute__((unused, cleanup(release)))' is not supported yet
void release(int *);
void f(void) {
    __attribute__((unused, cleanup(release))) int n = 1;
}
