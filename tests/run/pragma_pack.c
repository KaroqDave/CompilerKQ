#include <stddef.h>
#include <stdio.h>

#define SHOW(t, m) printf("%d %d %d\n", (int)sizeof(t), (int)_Alignof(t), (int)offsetof(t, m))
#define PACKED_BEGIN _Pragma("pack(push, 1)")
#define PACKED_END _Pragma("pack(pop)")

struct later;
#pragma pack(push, 1)
struct anonymous { char tag; struct { char c; int n; }; union { long l; char d; }; struct named { int x; } *p; };
#include <sys/stat.h>
struct header { char tag; int size; union { double d; char c; } value; short end; };
struct nested { char tag; struct { char c; long n; } inner; struct header header; };
typedef struct nested *nested_ptr;
struct later;
union mixed { int n; char text[5]; };
# pragma pack ( push )
#pragma pack()
struct plain { char tag; long n; };
#pragma pack(pop)
struct holder { char tag; struct plain plain; };
#pragma pack(pop)
struct later { char tag; double d; struct header header; };
PACKED_BEGIN
struct operator { char tag; void *p; };
PACKED_END
#pragma pack(1)
struct reset { char a; long b; };
#pragma pack()
struct after { char a; long b; };

static long sum(struct header h, struct later *l) { return h.size + h.end + l->header.size; }

int main(void) {
    SHOW(struct header, end); SHOW(struct nested, header); SHOW(union mixed, text);
    SHOW(struct plain, n); SHOW(struct holder, plain); SHOW(struct later, header);
    SHOW(struct operator, p); SHOW(struct reset, b); SHOW(struct after, b);
    SHOW(struct stat, st_size); SHOW(struct anonymous, n); SHOW(struct anonymous, p);
    struct header h = {'h', 70000, {1.5}, -3};
    struct later l = {'l', 2.5, h};
    struct nested n = {.inner.n = 1L << 40, .header = h};
    nested_ptr p = &n;
    printf("%ld %ld %d %g\n", sum(h, &l), p->inner.n, p->header.size, p->header.value.d);
    return 0;
}
