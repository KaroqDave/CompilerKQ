#define MODE 1
#include "pp/local_reinclude.h"
#undef MODE
#define MODE 2
#include "pp/local_reinclude.h"

int main(void) { return first() + second(); }
