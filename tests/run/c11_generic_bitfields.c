struct S { unsigned a:3; signed b:6; long l:32; unsigned c:8; } s;
#define type(x) _Generic((x), unsigned: 1, int: 2, long: 3, unsigned char: 4, default: 5)
int main(void) {
    if (type(s.a) != 5 || type(s.b) != 5 || type(s.l) != 2 || type(s.c) != 4) return 1;
    if (type(s.a = 1) != 5 || type(s.b++) != 5 || type((0, s.c)) != 4) return 2;
    if (type((unsigned)s.a) != 1 || type(+s.a) != 2) return 3;
    return 0;
}
