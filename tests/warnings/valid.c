// Code that looks a little suspect, but that gcc accepts without a warning
// as well.
#include <assert.h>
#include <ctype.h>
#include <errno.h>
#include <inttypes.h>
#include <setjmp.h>
#include <stdbool.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define DEBUG 0
#define TRACE(...) do { if (DEBUG) printf(__VA_ARGS__); } while (0)
#define MIN(a, b) ((a) < (b) ? (a) : (b))

static __attribute__((unused)) int spare(void) { return 1; }
static int later(void) __attribute__((__unused__));
static int later(void) { return 1; }
static int unused_data __attribute__((unused)) = 3;
static inline int helper(int n) { return n; }
static void fail(const char *text, ...) __attribute__((noreturn, format(printf, 1, 2)));
static void fail(const char *text, ...) {
    va_list ap;
    va_start(ap, text);
    vprintf(text, ap);
    va_end(ap);
    exit(1);
}
_Noreturn static void stop(void) { abort(); }

static int twice(int n) { return 2 * n; }
static int (*const table[])(int) = {twice};
static int is_odd(int n);
static int is_even(int n) { return n == 0 || is_odd(n - 1); }
static int is_odd(int n) { return n != 0 && is_even(n - 1); }

int exits(int n) { if (n) return 1; exit(2); }
int fails(int n) { if (n) return 1; fail("%d\n", n); }
int all_cases(int n) { switch (n) { case 1: return 3; default: stop(); } }
int asserts(int n) { assert(n && "positive"); abort(); }
int forever(int n) { for (;;) if (n++ > 9) return 1; }
int inner_break(int n) { while (1) { switch (n++) { case 1: break; case 9: return 1; } } }
int both(int n) { if (n) { return 1; } else { return 2; } }
int either(int n) { n ? exit(1) : abort(); }
#define CHECK(x) ((void)((x) || (fail("check\n"), 0)))
int never(int n) { if (n) return 1; CHECK(0); }
int checked(int n) { if (n || (exit(1), 0)) return 1; }
int negated(int n) { if (!n && (exit(1), 1)) ; else return 1; }
int by_size(void) { switch (sizeof(long)) { case 4: return 1; case 8: return 2; } }
int literal(int n) { while ("forever") if (n++ > 9) return 1; }
int leaves(int n) {
    void *to = n ? &&one : &&two;
    goto *to;
one: return 1;
two: return 2;
}
int traps(int n) { if (n) return 1; __builtin_unreachable(); }
int stores(void) {
    static _Atomic int total;
    const __auto_type step = 2;
    total = step;
    return total++;
}
int backwards(int n) { goto middle; top: return n; middle: n++; goto top; }

int locals(int n, int unused __attribute__((unused)), int dropped) {
    (void)dropped;
    int array[n], *p, sized;
    p = array;
    *p = 1;
    p[sizeof sized - sizeof sized] = 2;
    int __attribute__((unused)) a, b;
    int chained, value;
    chained = value = n;
    int count = 0;
    count++;
    errno = 0;
    jmp_buf env;
    if (setjmp(env)) return 1;
    extern int external(int);
    return array[0] + chained + count;
}

int expressions(int n, int m, char *p, volatile int *port) {
    *port;
    (void)(n == 1);
    n++, m--;
    p++;
    n ? printf("a") : printf("b");
    TRACE("%d", n);
    n > m && (m = 1);
    n || (m && (n = 1));
    int discarded;
    (void)(discarded = n);
    +printf("c");
    if (n++, n = m) m++;
    if ((n = m)) m++;
    while ((n = m) != 0) m--;
    if (n += m) m++;
    for (n = m; n; n = m) m--;
    n = (n && m) || n;
    n = (n << 1) + m;
    n = n + m * 2 - 1;
    n = n | 1 | m;
    n = MIN(n, m) & 1;
    n = !n & (m == 1);
    n = n && m == 1;
    if (n) {
        if (m) return 1;
    } else
        return 2;
    if (n) for (; m; m--) ;
    while (n--) ;
    if (n) {}
    return isdigit(*p) || isspace((unsigned char)*p) || p['a'];
}

// The attribute belongs to the parameter.
static void listen(const char *text, void (*log)(const char *, ...)
                   __attribute__((format(printf, 1, 2)))) {
    log("%s", text);
}
void listening(void) { listen("100%", 0); }

void formats(char *s, size_t n, void *p, const unsigned char *bytes) {
    short h = 1;
    printf("%d %c %hd %hhu %%\n", h, 'a', h, *bytes);
    printf("%zu %td %jd", n, s - s, (intmax_t)1);
    printf("%" PRIu64 " %" PRId32 "\n", (uint64_t)1, (int32_t)1);
    printf("%5.3d %-*.*s %+.2f %Lg", 1, 3, 4, s, 1.0f, 1.0L);
    printf("%s %p %p", (const char *)bytes, p, (void *)s);
    printf("%2$s %1$d", 1, s);
    printf(n ? "%d" : "%u", 1);
    printf("\x25s\t%d", s, 1);
    printf("%x %lu", -1, 1L);
    printf("%m");
    sscanf(s, "%d %*s %3s %[^]a] %c %lf %zu", &(int){0}, s, s, s, &(double){0}, &n);
    fprintf(stderr, "%s", strerror(errno));
}

// A project can use these names for functions of its own.
void warn(const char *topic, const char *fmt, ...);
void err(const char *fmt, ...);
void syslog(const char *fmt, int level, ...);
void other_functions(void) {
    warn("net", "lost %d packets", 3);
    err("%s: %d", "disk", 5);
    syslog("%d", 1, "a");
}

// gcc looks for side effects before folding.
int dropped(int n) {
    (1 ? 0 : later()), n++;
    0 ? later() : 1, n++;
    1 ? 0 : (0 && later()), n++;
    (1 ? 0 : later()) ? 1 : 2, n++;
    for (; n; 1 ? 0 : later(), n--) ;
    return (n++, 1 ? 0 : later()), n;
}
void booleans(int n, bool *b) {
    bool set;
    n && ++*b;
    n && (set = true);
    n && (set |= true);
}
struct bits { int flags : 7; };
void known(int n, unsigned *flags, struct bits *s) {
    n && (*flags |= 4);
    n || (*flags = n | 1);
    n && (s->flags |= 2);
}

// Attributes in the argument of a macro belong to the same declaration.
#define SAME(...) __VA_ARGS__
#define TWO(a, b) a b
#define UNUSED __attribute__((unused))
SAME(int in_argument(int n, int x UNUSED, int y UNUSED) { return n; })
SAME(SAME(int nested(int x UNUSED) { int a = 1; int b UNUSED = a; return 0; }))
int around(SAME(int x) UNUSED, SAME(int y UNUSED), SAME(SAME(UNUSED) int z)) { return 0; }
int split(TWO(int x, UNUSED), int y SAME(UNUSED)) { return 0; }
int variables(void) { SAME(UNUSED) int x; SAME(UNUSED int) y; SAME(int z UNUSED;) return 0; }
TWO(static int SAME(joined) UNUSED;, static int UNUSED alone;)
SAME(void quits(const char *, ...) __attribute__((noreturn, format(printf, 1, 2)));)
int quitting(int n) { if (n) return 1; quits("%d", n); }

// Nor do they get in the way of other macros.
#define NOT_UNUSED
#define ONE() 1
#define CALL(macro, ...) macro(__VA_ARGS__)
#define QUOTE(x) #x
#define TEXT(x) QUOTE(x)
#define JOIN(a, b) a##b
#define JOINED(a, b) JOIN(a, b)
int calls = SAME(ONE NOT_UNUSED) () + CALL(ONE, NOT_UNUSED);
_Static_assert(sizeof TEXT(a NOT_UNUSED b) == sizeof "a b", "text");
_Static_assert(JOINED(NOT_UNUSED 1 NOT_UNUSED, NOT_UNUSED 2) == 12, "number");

// A pointer can have the attribute as well.
extern void (*quit)(const char *) __attribute__((noreturn));
struct operations { void (*fail)(int) __attribute__((noreturn)); };
typedef void (*quitter)(int) __attribute__((noreturn));
int by_pointer(int n) { if (n) return 1; quit("bad"); }
int by_member(struct operations *o, int n) { if (n) return 1; o->fail(2); }
int by_type(quitter q, int n) { if (n) return 1; q(2); }
int by_parameter(void (*q)(int) __attribute__((noreturn)), int n) { if (n) return 1; q(2); }
int by_local(int n) { void gone(int) __attribute__((noreturn)); if (n) return 1; gone(2); }

int in_range(void) { switch (sizeof(long)) { case 1 ... 8: return 1; case 9 ... 16: ; } }
int negative(void) { switch (-3) { case -5 ... 2: return 1; } }
int wide(void) { switch (0x1ffffffffL) { case 1 ... 0x2ffffffffL: return 1; default: ; } }

void binary(unsigned *n) {
    printf("%b %#010b %lb %hhB", *n, 5u, 5ul, 5);
    sscanf("1", "%b", n);
}

int main(void) { printf("%d\n", table[0](helper(2)) + is_even(2)); }
