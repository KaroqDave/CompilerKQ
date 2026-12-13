// expect-error: 5:12: error: 'helper' is a variable, not a function
int helper(void) { return 1; }
int main(void) {
    int helper = 2;
    return helper();
}
