// expect-error: 4:16: error: the operand of '++' must be a variable
int main(void) {
    int a = 1;
    return a++ ++;
}
