// expect-error: 3:18: error: block-scope extern cannot have an initializer
int main(void) {
    extern int x = 1;
    return x;
}
