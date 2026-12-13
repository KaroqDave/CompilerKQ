// expect-error: 4:9: error: redefinition of 'f'
int main(void) {
    int f;
    int f(void);
    return 0;
}
