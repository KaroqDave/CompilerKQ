// expect-error: 4:11: error: the left side of an assignment must be a variable
int main(void) {
    int a = 1, b = 2;
    a + b += 3;
    return a;
}
