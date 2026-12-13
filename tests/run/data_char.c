char byte = -7;

char narrow(int n) {
    return n;
}

int promote(char c) {
    return c;
}

int main(void) {
    char bytes[3];
    bytes[0] = 'A';
    bytes[2] = 'Z';
    char *p = bytes + 1;
    if ((*p = 255) != -1 || *p >= 0) return 1;
    if ((*p += 128) != 127 || (*p)++ != 127 || *p != -128) return 2;
    if (--*p != 127 || bytes[0] != 'A' || bytes[2] != 'Z') return 3;
    if (narrow(254) != -2 || promote(253) != -3) return 4;
    char local = byte;
    if (local * 2 != -14 || local / 2 != -3) return 5;
    if ((byte *= 20) != 116 || byte != 116) return 6;
    return 0;
}
