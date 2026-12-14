// expect-error: 4:12: error: use of undeclared variable 'tmp'
int main(void) {
    int value = ({ int tmp = 5; tmp; });
    return tmp + value;
}
