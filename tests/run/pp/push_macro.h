// Saves and restores macros while another file is being recorded.
#pragma push_macro("LIMIT")
#undef LIMIT
#define LIMIT 9
static int inner_limit(void) { return LIMIT; }
#pragma pop_macro("LIMIT")
#ifdef __has_include
#if __has_include("once.h") && !__has_include("nowhere.h")
#define HEADER_PROBE 1
#endif
#endif
