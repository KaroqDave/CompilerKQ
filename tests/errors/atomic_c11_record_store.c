// expect-error: 4:8: error: cannot assign to an atomic record
struct pair { int a, b; };
void f(_Atomic struct pair *p, struct pair value) {
    *p = value;
}
