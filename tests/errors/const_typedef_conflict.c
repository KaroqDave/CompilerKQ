// expect-error: 3:13: error: redefinition of 'T'
typedef const int T;
typedef int T;
int main(void) { return 0; }
