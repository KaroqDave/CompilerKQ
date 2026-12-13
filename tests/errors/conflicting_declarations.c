// expect-error: 3:5: error: conflicting declarations of 'add': 1 parameter here, 2 parameters before
int add(int a, int b);
int add(int a) { return a; }
int main(void) { return add(1); }
