// expect-error: 3:9: error: redefinition of macro '__attribute__'
#define __attribute__(x)
#define __attribute__(xyz) xyz
