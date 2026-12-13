// expect-error: 5:12: error: use of undeclared variable 'i'
int main(void) {
    for (int i = 0; i < 3; i++)
        ;
    return i;
}
