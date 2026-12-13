#include <stdio.h>
struct A {
    char first;
    unsigned a : 5;
    signed b : 17;
    unsigned : 0;
    _Bool c : 1;
    unsigned char d : 6;
    unsigned long e : 40;
    short last;
};
union U { double number; unsigned long bits; };
int main(void) {
    struct A a = { 7, 30, -12, 1, 41, 0xabcdef0123UL, -15 };
    union U u = { .number = 1.5 };
    a.b -= a.a;
    a.d++;
    a.c = 2;
    printf("%zu %zu %d %d %d %d %d %lx %d %lx\n", sizeof a, _Alignof(struct A),
           a.first, a.a, a.b, a.c, a.d, (unsigned long)a.e, a.last, u.bits);
    return 0;
}
