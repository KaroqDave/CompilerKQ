// expect-error: 4:24: error: the left side of an assignment must be a variable
struct A { double x; };
struct A f(void) { return (struct A){1}; }
int main(void) { f().x = 2; }
