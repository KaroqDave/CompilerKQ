// expect-error: 4:8: error: expected '(', found 'x'
int main(void) {
    int x = 1;
    if x return 1;
    return 0;
}
