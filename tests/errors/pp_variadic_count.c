// expect-error: 3:25: error: 'printf' takes 1 argument, but 0 were given
#include <stdio.h>
int main(void) { return printf(); }
