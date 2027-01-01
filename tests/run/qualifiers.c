// What const, volatile and restrict must leave alone, and where they
// become part of a type.
#include <stdio.h>
#include <string.h>

typedef int Row[3];
typedef const int Fixed;

struct Inner { const int id; int n; };
struct Outer {
    const char *name;
    struct Inner inner[2];
    const unsigned low : 3;
    unsigned high : 5;
    union { const double d; long bits; };
};
union Both { const int fixed; int open; };

const Row grid[2] = {{1, 2, 3}, {4, 5, 6}};
extern const int grid[2][3];
const char text[] = "const";
static const struct Outer table[] = {{"a", {{1, 2}, {3, 4}}, 5, 6, {.bits = 7}}};
const volatile int mixed = 3;
volatile int const mixed;
const int *const addresses[] = {&grid[1][2], grid[0]};

// Qualifiers of the parameter itself and of the result don't matter.
int sum(const int n, const int *restrict const a);
int sum(int n, const int *a);
int sum(int n, const int a[restrict const static 1]) {
    int total = 0;
    for (int i = 0; i < n; i++) total += a[i];
    return total;
}
const int identity(volatile int n) { return n; }
int identity(int);
static int last(const Row a) { return a = a + 1, a[1]; }
static int count(const struct Inner *p) { return p->n; }
static int compare(const void *a, const void *b) { return *(const char *)a - *(const char *)b; }

#define TYPE(x) _Generic((x), \
    int *: 1, const int *: 2, volatile int *: 3, const volatile int *: 4, \
    void *: 5, const void *: 6, int (*)[3]: 7, const int (*)[3]: 8, \
    int *const *: 9, int **: 10, const int: 11, int: 12, int (*)(int): 13, \
    const char *: 14, default: 0)

int main(void) {
    int x = 1;
    const int y = 2;
    volatile int v = 3;
    int *const p = &x;
    const int *q = &x;
    int *restrict r = &x;
    void *any = &x;
    const Row row = {7, 8, 9};
    struct Outer o = table[0];
    const struct Outer *view = &o;
    int plain[3] = {1, 2, 3};
    int (*rows)[3] = &plain;

    *p += 4;
    q = &y;
    q++;
    --q;
    o.inner[1].n = 10;
    o.high = 9;
    o.name = text;
    o.bits++;
    ((union Both){1}).open = 2;
    *(int *)&o.inner[0].id = 11;
    v += x++;
    *r *= 2;
    (x ? &x : p)[0]++;
    _Generic(y, int: x) += 100;

    // Arrays pass qualifiers on to their elements, records to members.
    printf("%d %d %d %d\n", TYPE(row), TYPE(&row), TYPE(grid), TYPE(grid[1]));
    printf("%d %d %d\n", TYPE(&view->inner[0].n), TYPE(&o.inner[0].n), TYPE(&o.inner[0].id));
    printf("%d %d %d %d\n", TYPE(&y), TYPE(&v), TYPE(&mixed), TYPE(&p));
    // A value has no qualifiers.
    printf("%d %d %d %d %d\n", TYPE(y), TYPE((const int)x), TYPE(p), TYPE(r), TYPE(identity));
    printf("%d %d %d\n", TYPE(&(typeof(+y)){0}), TYPE(&(typeof(y)){0}), TYPE(&*&v));
    printf("%d %d %d\n", TYPE(__func__), TYPE(view->name), TYPE(&p[0]));
    // The arms of a conditional combine theirs.
    printf("%d %d %d %d\n", TYPE(x ? p : q), TYPE(x ? &v : q), TYPE(x ? q : any), TYPE(x ? p : any));
    printf("%d %d %d\n", TYPE(x ? q : 0), TYPE(x ? p : (void *)0), TYPE(x ? p : (const void *)0));
    printf("%d %d\n", TYPE(x ? rows : &row), TYPE(x ? &p : &r));

    Fixed z = row[1];
    const struct { int a, b[2]; } local = {.b = {z, 5}}, copied = local;
    static const char *const names[] = {"one", "two"};
    char sorted[] = "qualify";
    for (const char *s = sorted; *s; s++) x += compare(s, text) > 0;
    printf("%d %d %d %s\n", sum(3, row), last(row), count(&view->inner[1]), view->name);
    printf("%d %d %d %ld\n", o.inner[0].id, o.low, o.high, o.bits);
    printf("%d %d %d %d\n", x, v, z, copied.b[0] + copied.b[1]);
    printf("%s %s %zu %d %d\n", names[1], text, sizeof(text), *addresses[0], mixed);
    return q - &y + (any == r) + (int)strlen(names[0]);
}
