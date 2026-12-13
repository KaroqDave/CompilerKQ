#include <stdio.h>
#include <stdio.h>

#define GREETING "Hello, world!"

int main(void) {
    puts(GREETING);
    int n = printf("%s: %d %d %d %d %d %d %d\n", "arguments", 1, 2, 3, 4, 5, 6, 7);
    if (n != 25 || EOF >= 0 || BUFSIZ < 1) return 1;
    putchar('!');
    putchar('\n');
    return 0;
}
