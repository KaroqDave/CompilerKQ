#define HAVE_FOO
#define HAVE_BAR 3
#define USE_FOO defined HAVE_FOO
#define USE_ANY (defined(HAVE_NONE) || defined(HAVE_BAR))
#define IS(x) defined(x)
#define OPERATOR defined
#define OPEN defined (
#define NOT_HERE !defined(HAVE_NONE)
int main(void) {
    int bits = 0;
#if USE_FOO
    bits |= 1;
#endif
#if USE_ANY && NOT_HERE && !defined(HAVE_NONE)
    bits |= 2;
#endif
#if IS(HAVE_NONE) || !OPERATOR HAVE_FOO
    bits |= 4;
#elif OPERATOR(HAVE_BAR) && OPEN HAVE_FOO) + 1 == 2
    bits |= 8;
#endif
    return bits;
}
