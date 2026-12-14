#define SPACE(a) ({ unsigned char tmp = (a) - 9; tmp == 23 || tmp <= 4; })
static int calls;
static int read_char(int c) { calls++; return c; }

int main(void) {
    int tmp = 17;
    int i = 0;
    char *text = " \t\nX";
    while (SPACE(read_char(text[i++]))) {}
    if (i != 4 || calls != 4 || tmp != 17) return 1;
    if (i != 4 && SPACE(read_char('x'))) return 2;
    if (sizeof SPACE(read_char(' ')) != sizeof(int) || calls != 4) return 3;
    return 40 + ({ int n = SPACE(' '); n + SPACE('\r'); });
}
