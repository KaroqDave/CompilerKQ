// expect-error: 2:5: error: 'main' must take no parameters or (int, char **)
int main(int argc) { return argc; }
