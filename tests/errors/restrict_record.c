// expect-error: 3:1: error: 'restrict' requires a pointer to an object type
typedef struct S S;
restrict S *p;
int main(void) { return 0; }
