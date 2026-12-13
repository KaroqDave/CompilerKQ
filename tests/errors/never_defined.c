// expect-error: link failed:
int helper(int a);
int main(void) {
    return helper(1) + helper(2);
}
