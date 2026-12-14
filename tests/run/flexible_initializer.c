#include <stdio.h>
struct S { const char *label; int masks[]; };
static struct S top = {.masks = {1, 2, [4] = 42}, .label = "modes"};
int main(void) {
    static struct S inner = {"inner", {10, 11, 12}};
    static struct Text { int len; char text[]; } s = {3, "abc"};
    printf("%zu %s %d %d %s %d %s\n", sizeof(top), top.label, top.masks[3],
           top.masks[4], inner.label, inner.masks[2], s.text);
}
