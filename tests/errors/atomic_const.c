// expect-error: 3:7: error: cannot modify a const object
int main(void) { _Atomic const int n = 1;
    n += 1; }
