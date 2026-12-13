#define DO_PRAGMA(x) _Pragma(#x)
DO_PRAGMA(once)
int once(void) { return 12; }
