// expect-error: 3:13: error: conflicting types for 'f'
char *f(void);
const char *f(void);
int main(void) { return 0; }
