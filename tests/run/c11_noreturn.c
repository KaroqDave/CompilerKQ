#include <stdnoreturn.h>
#include <stdlib.h>

noreturn void finish(int);
void (*done)(int) = finish;

_Noreturn void finish(int code) { exit(code); }

int main(void) {
    extern void _Noreturn finish(int);
    done(42);
}
