int main(void) {
    char *s = "" "\x4" /* end the escape */ "A" "\\";
    return s[0] != 4 || s[1] != 'A' || s[2] != 92 || s[3] != 0;
}
