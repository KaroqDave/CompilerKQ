// expect-error: 3:12: error: expected a statement, found a declaration
int main(void) {
    if (1) int x = 2;
    return 0;
}
