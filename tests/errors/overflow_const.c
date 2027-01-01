// expect-error: 3:34: error: expected a pointer to an integer
int main(void) { const int n = 1;
    __builtin_add_overflow(1, 2, &n); return 0; }
