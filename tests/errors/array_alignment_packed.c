// expect-error: 3:10: error: '__attribute__((aligned(1), packed))' is not supported yet
#define __attribute__(x)
int a[3] __attribute__((aligned(1), packed));
