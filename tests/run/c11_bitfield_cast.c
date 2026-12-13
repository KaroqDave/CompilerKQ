struct S { unsigned b:3; unsigned one:1; int n:4; } s = {0, 1, -3};
int main(void) {
    if (!((unsigned)s.b - 1 > 0)) return 1;
    if (!((long)((unsigned)s.one << 31) > 0)) return 2;
    return sizeof((int)s.n) + sizeof((unsigned)s.b) + sizeof((int)s.b);
}
