// expect-error: 4:7: error: the left side of an assignment must be a variable
int main(void) {
    int x = 1;
    5 = x;
    return x;
}
