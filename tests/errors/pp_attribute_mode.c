// expect-error: 4:18: error: '__attribute__((mode(QI)))' is not supported yet
#define __attribute__(x)
#define CAT(x, y) x ## y
typedef int byte __attribute__((CAT(mo, de)(QI)));
int main(void) { return sizeof(byte); }
