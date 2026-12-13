// expect-error: 2:20: error: redefinition of 'a'
int add(int a, int a) { return a; }
int main(void) { return add(1, 2); }
