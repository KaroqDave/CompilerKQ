// expect-error: 3:12: error: incompatible types in conversion
int *f(_Atomic int *p) {
    return p;
}
