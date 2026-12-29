#define BONUS 2
int twice(int x) { return x * 2; }
int stateful(void) {
    static int base = 20;
    return base;
}
int main(void) { return twice(stateful()) + BONUS; }
