// expect-error: 4:7: error: cannot modify a const object
int main(void) {
    const int x = 1;
    x += 2;
    return 0;
}
