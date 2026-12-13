int inline sq(int x) { return x * x; }
int extern inline sq(int);
unsigned static long offset = 6;
int main(void) {
    int static n = 6;
    return sq(n) + offset;
}
