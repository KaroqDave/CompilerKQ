// expect-error: 3:9: error: redefinition of macro 'KERNEL_VERSION'
#define KERNEL_VERSION(a,b,c) (c)
#define KERNEL_VERSION(a,b,c) (b)
