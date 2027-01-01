// expect-error: 5:8: error: cannot modify a const object
typedef const int Fixed;
int main(void) {
    Fixed *p = 0;
    *p = 2;
    return 0;
}
