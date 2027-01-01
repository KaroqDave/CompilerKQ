// expect-error: 4:14: error: cannot modify a const object
int main(void) {
    const int x = 1;
    sizeof(x = 2);
    return 0;
}
