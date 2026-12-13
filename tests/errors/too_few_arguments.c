// expect-error: 3:25: error: 'add' takes 2 arguments, but 1 was given
int add(int a, int b) { return a + b; }
int main(void) { return add(1); }
