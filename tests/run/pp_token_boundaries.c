#define PLUS +
#define HALF /
#define EMPTY
#define DOT5 .5
#define CAT(a,b) a ## b
#define TEXT(x) #x
#define LONG_NAME a_name_long_enough_to_require_shared_storage

int main(void) {
    int CAT(a_name_long_enough_to_require_,shared_storage) = 40;
    int x = 2;
    int *p = &x;
    char text[] = TEXT(a_name_long_enough_to_require_shared_storage) "!";
    if (text[sizeof text - 2] != '!') return 1;
    if (LONG_NAME HALF *p != 20 || DOT5 * 2 != 1) return 2;
    return LONG_NAME PLUS EMPTY +x;
}
