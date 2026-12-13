#if !defined(__FILE__) || !defined(__LINE__) || !defined(__DATE__) || !defined(__TIME__)
#error missing predefined macros
#endif
#define LINE __LINE__
#define FILE_NAME __FILE__

int main(void) {
    char date[] = __DATE__;
    char time[] = __TIME__;
    if (date[3] != ' ' || date[6] != ' ' || date[11]) return 1;
    if (time[2] != ':' || time[5] != ':' || time[8]) return 2;
#line 80 "where.c"
    int line = LINE;
    char file[] = FILE_NAME;
    if (file[0] != 'w' || file[6] != 'c' || file[7]) return 3;
    return line + __LINE__;
}
