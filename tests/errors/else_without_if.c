// expect-error: 3:5: error: expected an expression, found 'else'
int main(void) {
    else return 1;
    return 0;
}
