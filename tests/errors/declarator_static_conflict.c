// expect-error: 3:12: error: static declaration of 'f' follows a non-static declaration
int f(void);
static int f(void);
