#define CAT(a, b) a ## b
#define CAT3(a, b, c) a ## b ## c
#define EXPAND_CAT(a, b) CAT(a, b)
#define ADD(a, b) 5 + a ## b
#define number ignored
#define number42 42
#define SUFFIX 42
#define CONSTANT num ## ber42

int main(void) {
    int v42 = 4;
    if (CAT(number, 42) != CONSTANT) return 1;
    if (EXPAND_CAT(v, SUFFIX) != 4) return 2;
    if (ADD(, 37) != CAT3(4, , 2)) return 3;
    if (CAT3(, , 7) + CAT3(8, , ) != 15) return 4;
    if (CAT(1 + 2, 3 + 4) != 28) return 5;
    return CAT(, ) 1 CAT(<, <) 5;
}
