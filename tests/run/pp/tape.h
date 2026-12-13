#pragma once
#if MODE /* shared
*/ == 1
#define RESULT first
#elif MODE == 2
#define SECOND
#define RESULT second
#else
#error unknown mode
#endif
#define VALUES "guarded.h"
#include VALUES
#include VALUES

#line START NAME
static int shared_value_from_header(void) {
    if (__LINE__ != START + 1 || __FILE__[0] != INITIAL) return 1;
    return RESULT;
}
