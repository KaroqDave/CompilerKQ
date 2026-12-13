#include <stddef.h>

struct Cmd { char *name; int (*run)(int); int v; };
struct Cmd t[] = {{"a", NULL, 42}};
int (*f)(int) = NULL;
int add(int x) { return x + 1; }
int main(void) {
    struct Cmd *p = t;
    if (f != (void *)0 || NULL != t[0].run) return 1;
    f = p ? add : NULL;
    if (f == NULL || f(3) != 4) return 2;
    f = (void *)(2 - 2);
    return (p ? p : NULL)->v + (f ? NULL : p)->v;
}
