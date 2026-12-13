#define HEADER(x) <x.h>
#include HEADER(stdio)
#if !defined(EOF) || EOF >= 0
#error expected EOF from system headers
#endif
#define REPORT(fmt, ...) printf(fmt "\n", __VA_ARGS__)
int main(void) {
    int n = REPORT("%s: %d", "answer", 42);
    return n != 11;
}
