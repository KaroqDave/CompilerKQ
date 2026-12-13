// expect-error: 3:12: error: call to undeclared function 'helper'
int main(void) {
    return helper(1);
}
int helper(int a) { return a; }
