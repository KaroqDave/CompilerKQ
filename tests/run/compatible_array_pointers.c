int (*global)[];
int (*global)[3];
int read(int (*)[]);
int read(int (*p)[3]) { return (*p)[2]; }

int main(void) {
    int a[3] = {1, 2, 42};
    int (*p)[] = &a;
    global = p;
    if (p != &a || sizeof *global != sizeof a) return 1;
    if (sizeof *(1 ? p : &a) != sizeof a) return 2;
    if (!_Generic(&a, int (*)[]: 1, default: 0)) return 3;
    if (!_Generic(p, int (*)[3]: 1, default: 0)) return 4;
    return read(p) != 42;
}
