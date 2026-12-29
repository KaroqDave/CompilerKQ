#ifdef RESTORE
#include "restore.h"
#warning object restored
#else
#define VALUE 42
#endif
int main(void) { return VALUE; }
