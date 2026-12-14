// expect-error: 3:19: error: use of undeclared variable 'missing'
int main(void) {
    if (0) return missing;
    return 0;
}
