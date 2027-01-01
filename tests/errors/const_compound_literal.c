// expect-error: 4:28: error: cannot modify a const object
int main(void) {
    (int[]){1, 2}[0] = 3;
    (const int[]){1, 2}[0] = 3;
    return 0;
}
