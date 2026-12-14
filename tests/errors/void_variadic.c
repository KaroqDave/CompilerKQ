// expect-error: 3:30: error: expected a value for variadic argument
int f(int x, ...);
int main(void) { return f(1, (void)0); }
