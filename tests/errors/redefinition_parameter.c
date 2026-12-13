// expect-error: 3:9: error: redefinition of 'a'
int twice(int a) {
    int a = 2;
    return a;
}
int main(void) { return twice(1); }
