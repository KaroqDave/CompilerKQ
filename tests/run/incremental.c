// Move both code and data before the cached functions.
#ifdef MOVE
int extra(int n) { return n * 2; }
int padding[] = {7, 9};
int spare;
#define STEP(n) (extra(n) - 1)
#else
#define STEP(n) ((n) + 1)
#endif

int base = 4;
int total;
int step(int n) { return STEP(n); }

int apply(int n) {
    int (*next)(int) = step;
    switch (n) {
    case 0: return 0;
    default: total = next(n) + base;
    }
    return total + step(1);
}

int main(void) {
    char *s = "!";
    return apply(2) + s[0];
}
