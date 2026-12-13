// expect-error: 4:8: error: the left side of an assignment must be a variable
int main(void) {
    int a = 1;
    +a = 3;
    return a;
}
