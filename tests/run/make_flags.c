#ifdef CHECK_MAKE_FLAGS
#include <stdio.h>
#include "my header.h"
#include "my header.h"
#ifndef _REENTRANT
#error missing thread feature macro
#endif
#if defined(__OPTIMIZE__) || __STDC_VERSION__ != 201112L
#error wrong build mode
#endif
#else
#define ANSWER 42
#endif
int main(void) { return ANSWER; }
