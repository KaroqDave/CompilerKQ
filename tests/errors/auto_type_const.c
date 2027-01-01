// expect-error: 3:7: error: cannot modify a const object
int main(void) { const __auto_type n = 1;
    n = 2; }
