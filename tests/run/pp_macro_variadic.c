#define CALL(fn, ...) fn(__VA_ARGS__)
#define SUM(...) add(__VA_ARGS__)
#define CALC(x, ...) (x __VA_ARGS__)

int zero(void) { return 0; }
int add(int a, int b, int c) { return a + b + c; }

int main(void) {
    int n = CALL(add, 1, (2 + 3), SUM(4, 5, 6));
    return CALC(n, * 2) + CALL(zero, );
}
