#define FILE_NAME "a\\b\"c\056h"
#line 42 FILE_NAME
int main(void) {
    char name[] = __FILE__;
    if (sizeof name != 8 || name[1] != '\\') return 1;
    return name[3] != '"' || name[5] != '.' || name[6] != 'h';
}
