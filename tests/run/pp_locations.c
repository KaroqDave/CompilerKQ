#define HERE __LINE__
#line 100 "logical.c"
int n = HERE;
int main(void) {
    if (n != 100 || __LINE__ != 102) return 1;
    if (__FILE__[0] != 'l' || __FILE__[8] != 'c') return 2;
    if (__TIME__[2] != ':' || __DATE__[3] != ' ') return 3;
    return 0;
}
