// expect-error: 2:25: error: no matching generic association
int main(void) { return _Generic(2, long: 1); }
