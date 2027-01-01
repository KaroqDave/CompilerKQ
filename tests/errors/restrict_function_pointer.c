// expect-error: 2:7: error: 'restrict' requires a pointer to an object type
int (*restrict f)(void);
int main(void) { return 0; }
