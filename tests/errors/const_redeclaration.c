// expect-error: 3:12: error: conflicting types for 'x'
extern const int x;
extern int x;
int main(void) { return 0; }
