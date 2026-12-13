int main(void) {
    int max = 2147483647;
    int min = -2147483647 - 1;
    if (max <= 0 || min >= 0) return 1;
    if (max - 1 != 2147483646) return 2;
    if (min + max != -1) return 3;
    if (min / 2 != -1073741824) return 4;
    if (max / 65536 != 32767) return 5;
    if (max % 1000 != 647) return 6;
    if (min % 1000 != -648) return 7;
    if (~max != min) return 8;
    if ((max >> 30) != 1) return 9;
    if ((min >> 31) != -1) return 10;
    if (0x7fffffff != max || 017777777777 != max) return 11;
    if (-max != min + 1) return 12;
    return (max & 0x55) + (min < max);
}
