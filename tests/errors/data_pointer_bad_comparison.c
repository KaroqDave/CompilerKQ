// expect-error: 2:43: error: invalid operands for binary operator
int main(void) { int x; char c; return &c == &x; }
