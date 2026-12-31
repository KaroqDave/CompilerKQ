#ifdef SHARED_HEADER
#include "value.h"
#else
#define VALUE 42
#endif
int main(void) { return VALUE; }
