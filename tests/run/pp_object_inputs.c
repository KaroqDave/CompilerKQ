#ifndef BASE
#define BASE 40
#endif
#ifdef USE_CONFIG
#define CONFIG <config.h>
#include CONFIG
#else
#define ADD 2
#endif
#if __has_include("optional_kqcc.h")
#define EXTRA 1
#else
#define EXTRA 0
#endif
int main(void) { return BASE + ADD + EXTRA; }
