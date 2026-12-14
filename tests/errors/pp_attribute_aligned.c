// expect-error: 5:11: error: '__attribute__((unused, aligned(32)))' is not supported yet
#define __attribute__(x)
#define __attribute__(xyz)
#define ALIGN(n) aligned(n)
int value __attribute__((unused, ALIGN(32)));
int main(void) { return 0; }
