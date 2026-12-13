// expect-error: earlier.c:70:10: error: undefined label 'missing'
#define EIGHT(x) x x x x x x x x
int main(void) {
#line 70 "earlier.c"
    goto missing;
#line 20 "later.c"
    EIGHT(EIGHT(EIGHT(;)))
    return 0;
}
