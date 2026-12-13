// expect-error: link failed: undefined reference to 'helper'
int helper(int a);
int main(void) {
    return helper(1) + helper(2);
}
