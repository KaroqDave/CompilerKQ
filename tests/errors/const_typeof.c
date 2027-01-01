// expect-error: 7:7: error: cannot modify a const object
int main(void) {
    const long x = 1;
    typeof(+x) a = 1;
    a = 2;
    typeof(x) b = 1;
    b = 2;
    return 0;
}
