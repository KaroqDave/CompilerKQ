#define LIMIT 1
#include "pp/push_macro.h"
#define SAVE(name) _Pragma(name)
#define TWICE(x) ((x) * 2)

#pragma push_macro("LIMIT")
#pragma push_macro("TWICE")
#pragma push_macro ( "ABSENT" )
#undef LIMIT
#define LIMIT 2
_Pragma("push_macro(\"LIMIT\")")
#undef LIMIT
#define LIMIT 3
#undef TWICE
#define TWICE(x) 0
#define ABSENT
static int inner = LIMIT + TWICE(1);
_Pragma("pop_macro(\"LIMIT\")") static int middle = LIMIT;
#pragma pop_macro("LIMIT")
#pragma pop_macro("TWICE")
#pragma pop_macro("ABSENT")
// Nothing is left to restore.
#pragma pop_macro("LIMIT")
#pragma pop_macro("TWICE")
#ifdef ABSENT
#error ABSENT was not defined before
#endif

#pragma push_macro("__LINE__")
#undef __LINE__
#define __LINE__ 77
static int line = __LINE__;
#pragma pop_macro("__LINE__")

int main(void) {
    return !(inner_limit() == 9 && inner == 3 && middle == 2 && LIMIT == 1 && TWICE(4) == 8
             && line == 77 && __LINE__ == 35);
}
