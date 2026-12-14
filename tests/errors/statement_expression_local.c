// expect-error: 3:31: error: jump or label in statement expression
int main(void) {
    return ({ int x; if (1) { return 1; } x; });
}
