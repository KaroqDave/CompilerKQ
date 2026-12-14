#ifndef __GNUC__
#define __attribute__(x)
#endif
#define ALIGN(n) __attribute__((aligned(n)))

struct Op { unsigned char number, kind; };
extern const char letters[] ALIGN(1);
const char letters[] ALIGN(1) = "ab";
static struct Op table[] ALIGN(2) = {{1, 2}, {3, 4}};
static char word[3] __attribute__((__aligned__(8))) = "ok";

int main(void) {
    char local[2] ALIGN(16) = "x";
    static unsigned char bytes[] ALIGN(4) = {3, 4};
    if ((unsigned long)table % 2 || (unsigned long)word % 8) return 1;
    if ((unsigned long)local % 16 || (unsigned long)bytes % 4) return 2;
    return letters[1] != 'b' || word[1] != 'k' || local[0] != 'x'
        || table[1].kind != bytes[1] || sizeof(table) != 4;
}
