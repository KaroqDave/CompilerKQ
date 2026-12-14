#if !defined(__linux) || __linux != __linux__
#error inconsistent Linux target macros
#endif

int main(void) { return __linux; }
