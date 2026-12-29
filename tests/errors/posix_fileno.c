// expect-error: 3:25: error: call to undeclared function 'fileno'. Check <stdio.h> and define _POSIX_C_SOURCE=200809L before including headers
#include <stdio.h>
int main(void) { return fileno(stdin); }
