// expect-error: 4:25: error: cannot modify a const object
int main(void) {
    const int x = 1;
    _Generic(x, int: x) = 2;
    return 0;
}
