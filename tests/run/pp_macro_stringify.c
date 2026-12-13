#define VALUE 42
#define RAW(...) #__VA_ARGS__
#define SHOW(x) RAW(x)
#define DISCARD(x) 0
#define PAIR(a, b) ((a) + (b))

int equal(char *a, char *b) {
    while (*a && *a == *b) { a++; b++; }
    return *a == *b;
}

int main(void) {
    if (!equal(RAW( VALUE/**/+   "A\n"  '\t' ), "VALUE + \"A\\n\" '\\t'")) return 1;
    if (!equal(SHOW(VALUE), "42")) return 2;
    if (!equal(RAW( ), "")) return 3;
    if (!equal(RAW(1,   2,
3), "1, 2, 3")) return 4;
    if (!equal(RAW(PAIR(1)), "PAIR(1)")) return 5;
    return DISCARD(PAIR(1));
}
