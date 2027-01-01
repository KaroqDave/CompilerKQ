// Each line that deserves warnings lists them. gcc must report the same.
#include <err.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <syslog.h>
#define ZERO 0

static int never_used(void) { return 1; } // 'never_used' defined but not used [-Wunused-function]
static int never_defined(int); // 'never_defined' declared 'static' but never defined [-Wunused-function]
static int recursive(int n) { return n ? recursive(n - 1) : 0; } // 'recursive' defined but not used [-Wunused-function]
static int callback(int n, void *data __attribute__((unused))) { return n; } // 'callback' defined but not used [-Wunused-function]
static int counter; // 'counter' defined but not used [-Wunused-variable]
static const int limit = 3; // 'limit' defined but not used [-Wunused-const-variable=]
static int *const fixed = 0; // 'fixed' defined but not used [-Wunused-const-variable=]
static int *const *chain; // 'chain' defined but not used [-Wunused-variable]
static const struct point *place; // 'place' defined but not used [-Wunused-variable]
static struct { const int x; } record; // 'record' defined but not used [-Wunused-variable]
typedef const int constant;
static constant named = 1; // 'named' defined but not used [-Wunused-const-variable=]
typedef char *text;
static const text title = 0; // 'title' defined but not used [-Wunused-const-variable=]
static const int *moving; // 'moving' defined but not used [-Wunused-variable]
__attribute__((format(printf, 2, 3))) void report(int level, const char *text, ...);

int falls_off(int n) {
    if (n) return 1;
} // control reaches end of non-void function [-Wreturn-type]
int missing_default(int n) {
    switch (n) {
    case 1: return 1;
    case 2: return 2;
    }
} // control reaches end of non-void function [-Wreturn-type]
int leaves_loop(int n) {
    while (1) {
        if (n++ > 3) break;
    }
} // control reaches end of non-void function [-Wreturn-type]
static void handler(void (*call)(int) __attribute__((noreturn))) { call(1); }
int not_noreturn(void) { handler(exit); } // control reaches end of non-void function [-Wreturn-type]
int wrong_size(void) {
    switch (sizeof(long)) {
    case 4: return 1;
    }
} // control reaches end of non-void function [-Wreturn-type]
int jumps_out(int n) {
    if (n) goto out;
    return 1;
out:;
} // control reaches end of non-void function [-Wreturn-type]

int locals(int used, int unused) { // unused parameter 'unused' [-Wunused-parameter]
    int a; // unused variable 'a' [-Wunused-variable]
    int b = used, c = 2; // unused variable 'b' [-Wunused-variable]
    int d; // variable 'd' set but not used [-Wunused-but-set-variable]
    static int e; // unused variable 'e' [-Wunused-variable]
    d = c;
    for (int i = 0, j = 0; i < 3; i++) c++; // unused variable 'j' [-Wunused-variable]
    {
        int c = 1; // unused variable 'c' [-Wunused-variable]
    }
    used = 3;
again: // label 'again' defined but not used [-Wunused-label]
    return c;
}
void parameter(int n) { // parameter 'n' set but not used [-Wunused-but-set-parameter]
    n = 2;
}

int parentheses(int n, int m) {
    if (n = m) m++; // suggest parentheses around assignment used as truth value [-Wparentheses]
    while (n = m) m--; // suggest parentheses around assignment used as truth value [-Wparentheses]
    for (; n = m;) m--; // suggest parentheses around assignment used as truth value [-Wparentheses]
    do m++; while (n = m); // suggest parentheses around assignment used as truth value [-Wparentheses]
    m += n || m && n; // suggest parentheses around '&&' within '||' [-Wparentheses]
    m += n << 1 + m; // suggest parentheses around '+' inside '<<' [-Wparentheses]
    m += n - 1 >> m; // suggest parentheses around '-' inside '>>' [-Wparentheses]
    m += n & m + 1; // suggest parentheses around '+' in operand of '&' [-Wparentheses]
    m += n | m & 1; // suggest parentheses around arithmetic in operand of '|' [-Wparentheses]
    m += n ^ m - 1; // suggest parentheses around arithmetic in operand of '^' [-Wparentheses]
    m += n & m == 1; // suggest parentheses around comparison in operand of '&' [-Wparentheses]
    m += n < 1 == m; // suggest parentheses around comparison in operand of '==' [-Wparentheses]
    m += 0 < n < m; // comparisons like 'X<=Y<=Z' do not have their mathematical meaning [-Wparentheses]
    m += !n & m; // suggest parentheses around operand of '!' or change '&' to '&&' or '!' to '~' [-Wparentheses]
    if (n) // suggest explicit braces to avoid ambiguous 'else' [-Wdangling-else]
        if (m) return 1;
        else return 2;
    return m;
}

void bodies(int n) {
    if (n); // suggest braces around empty body in an 'if' statement [-Wempty-body]
    if (n) n++;
    else; // suggest braces around empty body in an 'else' statement [-Wempty-body]
    do; // suggest braces around empty body in 'do' statement [-Wempty-body]
    while (n);
}

void values(int n, int m) {
    n == 1; // statement with no effect [-Wunused-value]
    -n; // statement with no effect [-Wunused-value]
    3; // statement with no effect [-Wunused-value]
    n && m++; // value computed is not used [-Wunused-value]
    n && (m = n); // value computed is not used [-Wunused-value]
    n + m++; // value computed is not used [-Wunused-value]
    n++, m == 1; // right-hand operand of comma expression has no effect [-Wunused-value]
    m = (n + 1, 2); // left-hand operand of comma expression has no effect [-Wunused-value]
}

int subscripts(int *row, char *text) {
    return row[*text]; // array subscript has type 'char' [-Wchar-subscripts]
}

struct point { int x, y; };
void formats(char *s, long n, void *p, struct point *at) {
    printf("%d", n); // format '%d' expects argument of type 'int', but argument 2 has type 'long int' [-Wformat=]
    printf("%s", 1); // format '%s' expects argument of type 'char *', but argument 2 has type 'int' [-Wformat=]
    printf("%s", p); // format '%s' expects argument of type 'char *', but argument 2 has type 'void *' [-Wformat=]
    printf("%p", 3); // format '%p' expects argument of type 'void *', but argument 2 has type 'int' [-Wformat=]
    printf("%f", 1); // format '%f' expects argument of type 'double', but argument 2 has type 'int' [-Wformat=]
    printf("%zu", 1); // format '%zu' expects argument of type 'size_t', but argument 2 has type 'int' [-Wformat=]
    printf("%lld", n); // format '%lld' expects argument of type 'long long int', but argument 2 has type 'long int' [-Wformat=]
    printf("%s", at); // format '%s' expects argument of type 'char *', but argument 2 has type 'struct point *' [-Wformat=]
    printf("%d %d", 1); // format '%d' expects a matching 'int' argument [-Wformat=]
    printf("%d", 1, 2); // too many arguments for format [-Wformat-extra-args]
    printf(""); // zero-length gnu_printf format string [-Wformat-zero-length]
    printf("a\0b"); // embedded '\0' in format [-Wformat-contains-nul]
    printf("%"); // spurious trailing '%' in format [-Wformat=]
    printf("%y"); // unknown conversion type character 'y' in format [-Wformat=]
    printf("%*d", n, 1); // field width specifier '*' expects argument of type 'int', but argument 2 has type 'long int' [-Wformat=]
    fprintf(stderr, "%d", s); // format '%d' expects argument of type 'int', but argument 3 has type 'char *' [-Wformat=]
    sscanf(s, "%d", &n); // format '%d' expects argument of type 'int *', but argument 3 has type 'long int *' [-Wformat=]
    report(ZERO, "%d", s); // format '%d' expects argument of type 'int', but argument 3 has type 'char *' [-Wformat=]
}

typedef const int frozen;
typedef int *const anchor;
static frozen limits[2]; // 'limits' defined but not used [-Wunused-const-variable=]
static anchor held; // 'held' defined but not used [-Wunused-const-variable=]
static _Atomic int tally; // 'tally' defined but not used [-Wunused-variable]
static __thread int own; // 'own' defined but not used [-Wunused-variable]
void qualified(const int *a, int *const *b, volatile char *const c, _Atomic int *d, frozen (*e)[2]) {
    printf("%d", a); // format '%d' expects argument of type 'int', but argument 2 has type 'const int *' [-Wformat=]
    printf("%d", b); // format '%d' expects argument of type 'int', but argument 2 has type 'int * const*' [-Wformat=]
    printf("%d", c); // format '%d' expects argument of type 'int', but argument 2 has type 'volatile char *' [-Wformat=]
    printf("%d", d); // format '%d' expects argument of type 'int', but argument 2 has type '_Atomic int *' [-Wformat=]
    printf("%s", (const char *)c);
    printf("%d %p", *e[0], (void *)b);
    _Atomic int set; // variable 'set' set but not used [-Wunused-but-set-variable]
    set = 1;
    __auto_type guess = 2; // unused variable 'guess' [-Wunused-variable]
    static __thread int cached; // unused variable 'cached' [-Wunused-variable]
}
int jumps(int n) {
    static void *const to[] = {&&out, &&back};
    goto *to[n];
back: return 1;
out:;
} // control reaches end of non-void function [-Wreturn-type]

void library(void) {
    warnx("%d", ""); // format '%d' expects argument of type 'int', but argument 2 has type 'char *' [-Wformat=]
    syslog(1, "%d", ""); // format '%d' expects argument of type 'int', but argument 3 has type 'char *' [-Wformat=]
    printf("%b", 1L); // format '%b' expects argument of type 'unsigned int', but argument 2 has type 'long int' [-Wformat=]
    printf("%B %d", 1); // format '%d' expects a matching 'int' argument [-Wformat=]
}

int folded(int n) {
    (1 ? 0 : n), n++; // left-hand operand of comma expression has no effect [-Wunused-value]
    (0 && folded(1)), n++; // value computed is not used [-Wunused-value]
    n && (folded(1), ++n); // value computed is not used [-Wunused-value]
    1 ? 0 : folded(1), n++; n == 1, n++; // left-hand operand of comma expression has no effect [-Wunused-value]
    return n;
}
void unknown(int n, unsigned *flags) {
    n && (*flags |= n); // value computed is not used [-Wunused-value]
    n && (*flags += 4); // value computed is not used [-Wunused-value]
}
int past_range(void) {
    switch (sizeof(long)) {
    case 1 ... 7: return 1;
    case 9 ... 16: return 2;
    }
} // control reaches end of non-void function [-Wreturn-type]
int out_of_range(void) {
    switch (sizeof(long)) {
    case 1 ... 7: return 1;
    case 8 ... 16:;
    }
} // control reaches end of non-void function [-Wreturn-type]

#define SAME(...) __VA_ARGS__
#define UNUSED __attribute__((unused))
SAME(int arguments(int x UNUSED, int y) { return 0; }) // unused parameter 'y' [-Wunused-parameter]
int shared(SAME(int x UNUSED), int y) { // unused parameter 'y' [-Wunused-parameter]
    SAME(int a UNUSED; int b;) // unused variable 'b' [-Wunused-variable]
    int c; // unused variable 'c' [-Wunused-variable]
    return 0;
}
SAME(static int first UNUSED;) static int second; // 'second' defined but not used [-Wunused-variable]

static int main(void) { return 0; } // 'main' is normally a non-static function [-Wmain] // 'main' defined but not used [-Wunused-function]
