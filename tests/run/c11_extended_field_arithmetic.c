struct S { unsigned long x:40; long y:41; unsigned long z:42; } s;

int main(void) {
    unsigned long mask = 0xffffffffffUL;
    if (s.x - 1 != mask || ~s.x != mask || (1 ? s.x : -1) - 1 != mask) return 1;
    if ((s.x + s.z) - 1 != 0x3ffffffffffUL || (s.x + s.y) - 1 != -1) return 2;
    if (s.x - 1L != -1 || s.x - 1UL != ~0UL) return 3;
    s.x = 2;
    if (-1 / s.x != mask / 2 || -s.x != mask - 1) return 4;
    s.x = mask;
    if ((s.x += 1) || s.x) return 5;
    return 0;
}
