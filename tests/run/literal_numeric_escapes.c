int main(void) {
    char *s = "\0\78\1012\x000fFg";
    if (s[0] != 0 || s[1] != 7 || s[2] != '8') return 1;
    if (s[3] != 'A' || s[4] != '2') return 2;
    if (s[5] != -1 || s[6] != 'g' || s[7] != 0) return 3;
    return '\377' != -1 || '\x80' != -128 || '\0' != 0;
}
