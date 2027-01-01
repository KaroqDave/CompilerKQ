// expect-error: 4:5: error: cannot modify a const object
int main(void) {
    const int x = 1;
    --x;
    return 0;
}
