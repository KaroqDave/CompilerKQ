// expect-error: 5:20: error: cannot modify a const object
int main(void) {
    int x = 1;
    const int y = 1;
    *(x ? &x : &y) = 2;
    return 0;
}
