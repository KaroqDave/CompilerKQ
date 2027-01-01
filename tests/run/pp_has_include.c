#include "pp/push_macro.h"
#ifndef __has_include
#error __has_include counts as a macro
#endif
#if defined(__has_include) && __has_include(<stdio.h>)
#define DIRECT 1
#endif
#define HAS(x) __has_include(x)
#define NAME <stddef.h>
#define HAS_NAME __has_include(NAME)
#if HAS(<stdio.h>) && HAS("pp/once.h") && !HAS(<no/such.h>) && HAS_NAME
#define INDIRECT 2
#endif
#undef __has_include
#ifdef __has_include
#error __has_include is gone
#endif
#define __has_include(x) 0
#if __has_include(<stdio.h>)
#error This is the macro of the program
#endif
int main(void) { return DIRECT + INDIRECT + HEADER_PROBE + inner_limit(); }
