#define EMPTY
#define VALUE (6 * 7)
#define VALUE  (6 /* gap */ *  7)
#define RESULT VALUE
int first = RESULT;
#undef VALUE
#define VALUE (first + 1)

int main(void) {
    return EMPTY RESULT;
}
