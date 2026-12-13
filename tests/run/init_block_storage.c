int next(void) {
    extern int seed;
    typedef struct { int value; int *base; } State;
    static State state = {.base = &seed};
    static int calls = 1;
    state.value += *state.base;
    return state.value + calls++;
}

int seed = 4;

int main(void) {
    int helper(int);
    if (next() != 5 || next() != 10) return 1;
    seed = 10;
    return helper(next()) != 42;
}

int helper(int n) { return 2 * n; }
