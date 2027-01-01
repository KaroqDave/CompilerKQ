// expect-error: 3:23: error: cannot modify a const object
int main(void) { int n = 1; const int old = 0;
    __atomic_load(&n, &old, 5); return 0; }
