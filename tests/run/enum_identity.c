#include <stdint.h>
#include <stdio.h>

#define same(a, b) printf("%d ", __builtin_types_compatible_p(a, b))
#define type(x) __typeof__(x)
#define kind(x) __builtin_choose_expr(__builtin_types_compatible_p(__typeof__(x), enum color), 1, 2)

enum color { RED, GREEN };
enum shape { ROUND, SQUARE };
enum sign { MINUS = -1, PLUS };
enum other { LESS = -1, MORE };
typedef enum { ONE } First;
typedef enum { TWO } Second;
typedef enum color Color, *Colors;
enum later;
typedef enum later *Later;
enum later { LATE };

static enum color tint = (enum shape)0, tints[3];
static enum shape form;
static unsigned count, total;
static First first;
static enum { LEFT } left;
static enum { RIGHT } right;
static unsigned (*count_all)(unsigned), (*total_all)(unsigned);
typedef void (*Callback)(enum shape);
struct item { unsigned size; int depth; } item;
struct list {
    struct item *items, entries[2];
    unsigned refs, (*get)(unsigned), (*paint)(enum color);
    enum shape form;
} list;
static unsigned get(unsigned n) { return n; }
static unsigned *const counts = &count;

static void parameters(enum color a, unsigned (*call)(enum shape), enum shape b[sizeof(enum color)], unsigned c) {
    (void)call;
    same(type(a), enum color), same(type(a), enum shape), same(type(b), enum shape *);
    same(type(b), enum color *), same(type(a), type(c));
}

int main(void) {
    same(enum color, enum shape), same(enum color, enum color), same(enum color, unsigned);
    same(unsigned, enum shape), same(enum color, int), same(enum sign, int), same(enum sign, enum other);
    same(First, Second), same(First, First), same(Color, enum color), same(Color, enum shape);
    same(Colors, enum color *), same(Colors, enum shape *), same(Colors, unsigned *);
    same(Later, enum later *), same(Later, enum shape *);
    same(enum color[3], enum shape[3]), same(enum color[], enum color[3]);
    same(const enum color, volatile enum shape), same(_Atomic(enum color), enum color);
    same(_Atomic(enum color), enum shape);
    puts("");

    enum color c = (enum shape)0, d __attribute__((aligned(sizeof(enum shape)))) = 0, *p = &c;
    unsigned u = 0;
    static enum shape s;
    extern enum shape outside;
    (void)d, (void)p, (void)u;
    same(type(c), type(d)), same(type(d), enum shape), same(type(c), type(s)), same(type(outside), type(s));
    same(type(tint), type(c)), same(type(tint), type(form)), same(type(tints), enum color[]);
    same(type(p), enum color *), same(type(p), type(&form) *), same(type(left), type(right));
    same(type(first), First), same(type(first), Second), same(type(type(c)), enum shape);
    puts("");

    // Integers that are not written as an enum.
    same(type(count), type(total)), same(type(u), type(c)), same(type(u), enum shape);
    same(type(item.size), uint32_t), same(type(item.depth), int), same(type(&item.size), unsigned *);
    same(type(u + 1), unsigned), same(type(RED), int), same(void (*)(unsigned char), void (*)(char));
    same(unsigned (*)(unsigned, int), unsigned (*)(unsigned, int)), same(type(count_all), type(total_all));
    same(type(count_all), unsigned (*)(enum color)), same(Callback, void (*)(unsigned));
    puts("");
    {
        enum color { INNER };
        unsigned c = 0;
        enum color other = INNER;
        (void)c, (void)other;
        same(type(c), enum color), same(type(tint), enum color), same(type(other), enum color);
        same(type(other), type(d));
    }
    same(type(c), enum shape);
    puts("");

    // Expressions that name no enum.
    struct list *const l = &list;
    same(type(*counts), type(list.refs)), same(type(l->refs), type(item.size)), same(type(get(1)), type(l->refs));
    same(type(((struct list *)0)->refs), type(*&list.refs)), same(type(((const volatile struct list *)0)->items->size), type(*counts));
    same(type(l->get), type(&get)), same(type(l->entries[GREEN].size), type(l->items[1].size));
    same(type(&l->refs), type(&counts[sizeof l->form])), same(type(l->form), unsigned), same(type(l->refs), type(l->form));
    same(type(/* enum */ l->refs), type(counts[RED]));
    puts("");
    parameters(c, 0, &s, u);
    printf("%d %d\n", kind(s), kind(c));
    return 0;
}
