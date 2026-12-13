// expect-error: 6:12: error: use of undeclared variable 'inner'
int main(void) {
    {
        int inner = 1;
    }
    return inner;
}
