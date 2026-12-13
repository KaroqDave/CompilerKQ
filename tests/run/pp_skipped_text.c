#if 0
#error This shouldn't happen
#define BAD "unterminated
#if "also skipped
#endif
%:elif 2 > 1
#define VALUE 42
#elif "not evaluated
#error wrong branch
#endif
#warning Don't panic
#pragma unknown Don't panic
int main(void) { return VALUE; }
