// expect-error: 3:25: error: this attribute is not supported after a type
#include <stddef.h>
struct s { int fd; long __attribute__((aligned(16))) key; };
