// expect-error: 3:12: error: 'break' outside of a loop or switch
int main(void) {
    if (1) break;
    return 0;
}
