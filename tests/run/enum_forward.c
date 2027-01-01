#include <stdio.h>
#include <stdint.h>

typedef enum color color_t;
struct pixel { enum color *color; color_t (*pick)(color_t); };
enum color { RED, GREEN = 5, BLUE };
enum color last = BLUE;

enum shade { DARK };
static int shadow(void) {
    // Neither enum is the one at file scope.
    enum shade { LIGHT = -1 };
    { enum tint *early; enum color { PINK = -7 }; (void)early; if ((enum color)PINK > 0) return 1; }
    enum tint { PALE = -2 };
    return (enum shade)LIGHT + (enum tint)PALE;
}

static color_t next(color_t c) { return c == BLUE ? RED : c + 1; }

__attribute__((aligned(64))) static const int table[3] = {1, 2, 3};
__attribute__((aligned(256))) int zero;
extern char page[10] __attribute__((aligned(4096)));
char page[10];

int main(void) {
    enum inner;
    enum inner { X = 3 };
    static char local[3] __attribute__((aligned(128))) = "ab";
    struct pixel p = {&last, next};
    color_t c = p.pick(*p.color);
    printf("%d %d %d %d\n", c, (int)sizeof(color_t), (color_t)-1 > 0, X);
    printf("%d\n", shadow());
    return (uintptr_t)table % 64 + (uintptr_t)&zero % 256 + (uintptr_t)page % 4096
        + (uintptr_t)local % 128;
}
