unsigned short pair[2];

int main(void) {
    signed char c = -90;
    unsigned char b = c;
    short s = -12345;
    unsigned short t = s;
    if (c != -90L || b != 166L || s != -12345LL || t != 53191UL) return 1;
    if ((unsigned long)c != ~89UL || (long long)(short)s != -12345LL) return 2;
    if ((b += 100) != 10 || b != 10 || (t *= 2) != 40846) return 3;
    if ((s /= 5) != -2469 || (s %= 10) != -9) return 4;
    pair[0] = 65535;
    pair[1] = 0x1234;
    int i = 0;
    if (pair[i++]++ != 65535 || i != 1 || pair[0] || pair[1] != 0x1234) return 5;
    if (--pair[0] != 65535 || (pair[0] <<= 1) != 65534) return 6;
    if ((pair[1] = 0x100000007UL) != 7 || pair[1] != 7) return 7;
    _Bool flag = -256;
    if (!flag || !++flag || !flag-- || flag) return 8;
    if (!--flag || (flag += -1) || flag) return 9;
    return 0;
}
