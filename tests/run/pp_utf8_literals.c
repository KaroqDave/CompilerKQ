#include <stdio.h>
#define TEST(name) printf("test — %s\n", name)
#define UTF8(text) u8 ## text
#define SPELL(x) #x
int main(void) {
    TEST(UTF8("café") " 水");
    puts(SPELL(u8"世界"));
    return 0;
}
