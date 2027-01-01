// expect-error: 4:18: error: expected a scalar or void result in statement expression
struct pair { int a, b; };
int f(struct pair p) {
    return ({ p; p; }).a;
}
