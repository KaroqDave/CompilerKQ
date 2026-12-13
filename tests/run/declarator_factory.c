int inc(int x) { return x + 1; }
int dec(int x) { return x - 1; }

int (*choose(int, int (*)(int)))(int);
int (*choose(int x, int (*other)(int x)))(int x) {
    if (x) return inc;
    return other;
}

typedef int (*Operation)(int);
typedef Operation (*Factory)(int, Operation);

int main(void) {
    Factory get = choose;
    int (*(*table[2])(int, int (*)(int)))(int) = { choose, get };
    return table[0](1, dec)(10) + table[1](0, dec)(32);
}
