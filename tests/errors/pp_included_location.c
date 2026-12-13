// expect-error: broken.h:2:12: error: use of undeclared variable 'unknown'
#include "broken.h"
int main(void) { return failing(); }
