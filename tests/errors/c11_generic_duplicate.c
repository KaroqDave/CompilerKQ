// expect-error: 2:45: error: duplicate generic association
int main(void) { return _Generic(2, int: 1, signed: 2); }
