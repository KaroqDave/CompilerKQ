// expect-error: 3:5: error: use of undeclared variable 'x'
int main(void) {
    x = 5;
    int x;
    return x;
}
