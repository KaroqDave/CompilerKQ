// expect-error: 3:17: error: cannot modify a const object
int main(void) {
    __func__[0] = 0;
    return 0;
}
