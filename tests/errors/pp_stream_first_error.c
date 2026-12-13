// expect-error: 3:25: error: use of undeclared variable 'missing'
#define BAD(x) x
int main(void) { return missing; }
BAD(1, 2)
