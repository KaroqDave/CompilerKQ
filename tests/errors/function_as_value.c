// expect-error: 4:12: error: function 'helper' used as a value; function pointers are not supported yet
int helper(void) { return 1; }
int main(void) {
    return helper;
}
