// expect-error: 4:5: error: 'continue' outside of a loop
int main(void) {
    while (0) {}
    continue;
    return 0;
}
