// expect-error: 3:26: error: expected an expression, found 'if'
int main(void) {
    return ({ int x = 1; if (x) x++; x; });
}
