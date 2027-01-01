#include <stdio.h>

struct point { int x, y; const char *name; };
union value { struct { int a, b; } pair; char text[8]; };

static int table[] = {[2 ... 4] = 7, 8, [1] = 5, [3] = 9, [6 ... 7] = 1};
static const char *names[6] = {[0 ... 5] = "none", [2] = "two", [4 ... 5] = 0};
static char texts[4][6] = {[0 ... 3] = "abcd", [1] = "x", [2][1] = '!'};
static struct point points[5] = {[0 ... 3] = {1, 2, "p"}, [1].y = 8, [2 ... 3].x = 6, 7, "q", {3}};
static union value values[3] = {[0 ... 2].pair.a = 1, [1].pair.b = 2, [2].text = "hi"};
static int *targets[4] = {[1 ... 3] = &table[2], [2] = 0};
static struct { char c; int rows[3][3]; } nested = {.rows[0 ... 1] = {1, [1 ... 2] = 2}, {[0 ... 1] = 3}};

static void show(const int *p, int count) {
    for (int i = 0; i < count; i++) printf("%d ", p[i]);
    puts("");
}

static struct point plain[4] = {[0 ... 1] = 5, 6, "plain", 7};
static struct { struct point p[2]; int after; } deep[3] = {[0 ... 1].p[1].y = 4, "deep", 9, 1};

int main(void) {
    for (int i = 0; i < 4; i++)
        printf("%d %d %s, ", plain[i].x, plain[i].y, plain[i].name ? plain[i].name : "-");
    for (int i = 0; i < 3; i++)
        printf("%d %d %s %d, ", deep[i].p[0].x, deep[i].p[1].y,
               deep[i].p[1].name ? deep[i].p[1].name : "-", deep[i].after);
    show(table, sizeof table / sizeof *table);
    for (int i = 0; i < 6; i++) printf("%s ", names[i] ? names[i] : "-");
    for (int i = 0; i < 4; i++) printf("%s %d ", texts[i], targets[i] ? *targets[i] : -1);
    for (int i = 0; i < 5; i++)
        printf("%d %d %s, ", points[i].x, points[i].y, points[i].name ? points[i].name : "-");
    for (int i = 0; i < 2; i++) printf("%d %d ", values[i].pair.a, values[i].pair.b);
    printf("%s\n", values[2].text);
    show(nested.rows[0], 9);

    int local[10] = {[0 ... 9] = -1, [5] = 4, [7 ... 8] = 2 * 3};
    struct point copies[3] = {[0 ... 1] = {.y = 3, .name = "local"}, [1].x = 2};
    unsigned char bytes[] = {[0 ... 2] = 250, 1};
    show(local, 10);
    for (int i = 0; i < 3; i++) printf("%d %d %d ", copies[i].x, copies[i].y, copies[i].name != 0);
    printf("%d %d %d\n", (int)sizeof bytes, bytes[2], bytes[3]);
    return ((int[]){[1 ... 3] = 9})[2];
}
