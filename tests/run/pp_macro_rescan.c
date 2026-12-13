#define PLUS_ONE(n) ((n) + 1)
#define CALL PLUS_ONE
#define NAME() CALL
#define OPEN CALL(
#define SECOND(a, b) b
#define PAIR 19, 23
#define APPLY(f, args) f(args)
#define ID(x) x

int main(void) {
    int n = NAME()(CALL(3));
    n += OPEN 10);
    n += ID(PLUS_ONE)(APPLY(SECOND, PAIR));
    return PLUS_ONE(
        PLUS_ONE(n)
    );
}
