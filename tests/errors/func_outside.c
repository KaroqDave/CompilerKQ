// expect-error: 3:11: error: use of undeclared variable '__func__'
int main(void) { return 0; }
char *p = __func__;
