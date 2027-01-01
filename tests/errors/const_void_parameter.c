// expect-error: 2:7: error: 'void' parameter cannot be qualified
int f(const void);
int main(void) { return 0; }
