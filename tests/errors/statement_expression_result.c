// expect-error: 4:9: error: only int results are supported in statement expressions
int main(void) {
    return ({ unsigned long bit = 2;
        bit < 64 ? 1UL << bit : 0; });
}
