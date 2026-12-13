// expect-error: 4:12: error: incompatible types in conversion
int helper(void) { return 1; }
int main(void) {
    return helper;
}
