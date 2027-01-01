// expect-error: 3:4: error: this operation on an atomic object is not supported
void f(_Atomic int *p) {
*p *= 3;
}
