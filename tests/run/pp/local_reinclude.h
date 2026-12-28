#if MODE == 1
#line 20 "first.h"
static int first(void) { return __FILE__[0] == 'f' ? __LINE__ : 0; }
#else
#line 22 "second.h"
static int second(void) { return __FILE__[0] == 's' ? __LINE__ : 0; }
#endif
