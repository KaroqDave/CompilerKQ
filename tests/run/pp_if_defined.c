#define FLAG 0
#define EMPTY
#define ADD(a, b) ((a) + (b))

#if defined(MISSING) || MISSING || FLAG
#error Unknown identifiers and FLAG must evaluate to zero
#elif defined FLAG && defined(EMPTY) && defined ADD && defined(__LINE__)
#if ADD(FLAG, 7) == 7 && !defined MISSING
int main(void) { return 42; }
#endif
#endif
