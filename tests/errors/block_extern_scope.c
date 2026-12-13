// expect-error: 3:25: error: use of undeclared variable 'value'
int f(void) { extern int value; return value; }
int main(void) { return value; }
int value = 5;
