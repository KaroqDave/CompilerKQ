// expect-error: 4:12: error: use of undeclared variable 'LOCAL'
int main(void) {
    if (sizeof(enum { LOCAL = 1 })) {}
    return LOCAL;
}
