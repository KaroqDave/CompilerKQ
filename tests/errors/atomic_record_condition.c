// expect-error: 4:12: error: expected an integer or pointer
struct pair { int a, b; };
int f(_Atomic struct pair *p) {
    return !*p;
}
