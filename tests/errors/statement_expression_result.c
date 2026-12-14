// expect-error: 4:9: error: expected a non-bit-field integer result in statement expression
int main(void) {
    return ({ unsigned long bit = 2;
        (double)bit; });
}
