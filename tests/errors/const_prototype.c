// expect-error: 3:5: error: conflicting types for 'f'
int f(const char *);
int f(char *);
int main(void) { return 0; }
