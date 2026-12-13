// expect-error: 3:13: error: 'switch' expression must have integer type
int main(void) {
    switch (1.5) {}
    return 0;
}
