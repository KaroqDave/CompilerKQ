// Disabled features and width checks need no definition of the fallback.
extern int unavailable(void);
static int dispatch(int n) {
    if (n == 0 || (0 && unavailable())) return 0;
    if (0 && n) unavailable();
    if (sizeof(unsigned) == 4) return n;
    return unavailable();
}

int main(void) {
    unsigned short key = 42;
    if (sizeof(key) == 1) return unavailable();
    else if (sizeof(key) != 2) return unavailable();
    return sizeof(key) == 2 ? dispatch(key) : unavailable();
}
