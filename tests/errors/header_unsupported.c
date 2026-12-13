// expect-error: 3:25: error: call to undeclared function 'strtold'
#include <stdlib.h>
int main(void) { return strtold("0", 0); }
