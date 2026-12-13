// expect-error: 3:30: error: incompatible types in conversion
int read(int *p) { return *p; }
int main(void) { return read(1); }
