// expect-error: 3:25: error: call to undeclared function 'cabs'
#include <complex.h>
int main(void) { return cabs(0); }
