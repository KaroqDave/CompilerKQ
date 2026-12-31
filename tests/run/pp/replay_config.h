#pragma once
#ifdef WIDE
#define WIDTH(n) ((n) + BASE)
#else
#define WIDTH(n) (n)
#endif
#undef LIMIT
#define LIMIT 9
#if defined(MODE) && LEVEL > 1
#define EXTRA_FIELD long extra;
#elif !defined(MODE)
#define EXTRA_FIELD
#else
#define EXTRA_FIELD char extra;
#endif
struct config;
int configure(const struct config *from, unsigned long size);
enum { FIRST = 1, SECOND };
#define JOIN(a, b) a##b
struct config { EXTRA_FIELD int value; };
#warning end of config
int after_warning;
