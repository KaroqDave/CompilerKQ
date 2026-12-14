#define TWICE(x) ((x) + (x))
#define ADD + +
int f(int x) { return TWICE(x) ADD 2; }
int main(void) { return f(20); }
