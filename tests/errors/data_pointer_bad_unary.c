// expect-error: 2:32: error: unary operator requires an integer
int main(void) { int x; return -&x; }
