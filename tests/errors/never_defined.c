// expect-error: 4:12: error: function 'helper' is declared but never defined
int helper(int a);
int main(void) {
    return helper(1) + helper(2);
}
