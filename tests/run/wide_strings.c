#include <stddef.h>
#include <stdio.h>
#include <wchar.h>

#define WIDE(x) L ## x
#define SHOW(s) show(#s, sizeof(s), sizeof((s)[0]), s)

static wchar_t greeting[] = L"h\u00e9llo \x4321\101z\n";
static wchar_t padded[6] = L"ab", exact[2] = L"cd";
static const wchar_t *names[] = {L"one", WIDE("two") L" and" " three", L""};
static unsigned short utf16[] = u"a\U0001F600é\xffff";
static unsigned utf32[] = {U"a\U0001F600é\xffffffff"};
static struct { char tag; wchar_t text[4]; const unsigned short *more; } record = {'x', L"abc", u"de"};
static wchar_t rows[][4] = {L"ab", {L"cde"}, L"fghi"};

static void show(const char *name, int size, int width, const void *data) {
    printf("%s %d:", name, size);
    for (int i = 0; i < size; i += width) {
        if (width == 1) printf(" %d", ((const signed char *)data)[i]);
        if (width == 2) printf(" %d", *(const unsigned short *)((const char *)data + i));
        if (width == 4) printf(" %d", *(const int *)((const char *)data + i));
    }
    puts("");
}

int main(void) {
    SHOW(greeting); SHOW(padded); SHOW(exact); SHOW(utf16); SHOW(utf32);
    SHOW(record.text); SHOW(rows[2]); SHOW(L"q\0r"); SHOW(u"q" "r"); SHOW(U"\?\\\"");
    wchar_t local[] = L"local", part[3] = {L"x"};
    SHOW(local); SHOW(part); SHOW("\e[0m");
    printf("%d %d %d %d\n", (int)sizeof rows, (int)wcslen(names[1]), names[1][5], record.more[1]);
    for (int i = 0; i < 64; i++) {
        // Each string must be aligned, whatever precedes it.
        const char *odd = "x";
        if ((size_t)L"y" % 4 || (size_t)U"y" % 4 || (size_t)u"y" % 2 || *odd != 'x') return 1;
    }
    _Static_assert(_Generic(L"a", wchar_t *: 1, default: 0), "wchar_t");
    _Static_assert(_Generic(u"a"[0], unsigned short: 1, default: 0), "char16_t");
    _Static_assert(_Generic(U'a', unsigned: 1, default: 0), "char32_t");
    _Static_assert(_Generic(u'a', unsigned short: 1, default: 0), "char16_t");
#if 'ab' != 24930 || u'\u03c0' != 960 || U'b' != 98
#error wrong constant
#endif
#if U'\xffffffff' < 0 || u'\xffff' < 0 || L'\xffffffff' > 0 || U'a' - 98 < 0
#error wrong sign
#endif
    printf("%d %d %d %d %d\n", 'ab', 'abcd', '\377\376\375\374', 'a\0', 'é');
    printf("%d %d %ls\n", u'\uffee', U'\U0001F600' > 0, names[1]);
    switch (padded[1]) { case L'b': return 0; }
    return 2;
}
