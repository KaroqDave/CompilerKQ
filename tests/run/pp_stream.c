// The replacement spans several parser refills and ends in a macro name.
// Its argument list starts on a later line, outside the replacement.
#define ADD(x) + (x)
#define ONES +1+1+1+1+1+1+1+1
#define EIGHT(x) x x x x x x x x
#define SUM 0 EIGHT(EIGHT(ONES)) ADD
#define NUMBER 9
int total = SUM
    /* whitespace between the name and '(' */
    (
        NUMBER
    );
#undef NUMBER
#define NUMBER 4
int main(void) {
    return total == 521 && SUM(NUMBER) == 516 ? 42 : 1;
}
