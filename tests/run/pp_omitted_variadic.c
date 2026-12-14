#define ACTS(name, ...) typedef struct { int a; __VA_ARGS__ } action_##name;
ACTS(print)
ACTS(test, int n; int m;)
#define EXTEND(x, rest...) x rest
int main(void) {
    action_print p = {17};
    action_test t = {10, 11, 4};
    return EXTEND(p.a) + EXTEND(t.a, + t.n + t.m);
}
