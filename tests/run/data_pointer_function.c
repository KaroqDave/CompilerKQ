int (*fp)(int);
int plus_one(int n) { return n + 1; }
int main(void) {
    if (fp) return 1;
    fp = &plus_one;
    return (*fp)(41);
}
