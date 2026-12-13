// expect-error: 3:25: error: use of undeclared variable 'unknown'
#define NAME unknown
int main(void) { return NAME; }
