// expect-error: 2:25: error: call to undeclared function 'read'. Check that <unistd.h> is included
int main(void) { return read(0, 0, 0); }
