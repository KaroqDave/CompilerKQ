// expect-error: 4:12: error: 'x' is a variable, not a function
int main(void) {
    int x = 1;
    return x(2);
}
