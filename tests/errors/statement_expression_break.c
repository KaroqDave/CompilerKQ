// expect-error: 4:16: error: jump or label in statement expression
int f(int n) {
    for (;;)
        n += ({break; 1; });
}
