// expect-error: 2:10: error: 'unsigned' is not supported yet
int half(unsigned n) { return n / 2; }
int main(void) { return half(4); }
