// expect-error: 4:12: error: the operand of '--' must be a variable
int main(void) {
    int a = 1, b = 2;
    return --(a + b);
}
