// expect-error: 3:31: error: cannot modify a const object
int f(const int);
int f(const int n) { return n = 2; }
int main(void) { return f(1); }
