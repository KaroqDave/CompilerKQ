// expect-error: 3:5: error: 'restrict' requires a pointer to an object type
int *restrict p;
int restrict n;
int main(void) { return 0; }
