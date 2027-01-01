// expect-error: 3:35: error: cannot modify a const object
int main(void) {
    for (const int i = 0; i < 3; i++) {}
    return 0;
}
