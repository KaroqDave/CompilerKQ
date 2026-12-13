// expect-error: 3:25: error: call to undeclared function 'helper'
int f(void) { int helper(void); return helper(); }
int main(void) { return helper(); }
int helper(void) { return 1; }
