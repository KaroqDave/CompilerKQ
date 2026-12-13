struct S { unsigned long b:40; } s;
int main(void) {
    s.b = 0xffffffffffUL;
    switch (s.b) {
    case -1: return 42;
    default: return 0;
    }
}
