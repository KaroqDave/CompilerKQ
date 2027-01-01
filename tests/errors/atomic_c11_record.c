// expect-error: 4:24: error: incompatible types in conversion
struct pair { int a, b; };
void f(_Atomic struct pair *p) {
    struct pair copy = *p;
}
