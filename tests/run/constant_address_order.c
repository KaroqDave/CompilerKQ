// Addresses compare as unsigned, also in a constant.
static int above = (char *)-1 > (char *)0;
static int order = ((char *)-1 >= (char *)8) + 2 * ((char *)-1 < (char *)8) +
                   4 * ((char *)-1 <= (char *)8) + 8 * ((char *)-8 < (char *)-1);

int main(void) {
    char *high = (char *)-4095;
    if (!above || order != 9) return 1;
    // The values of system calls that failed.
    if ((char *)-4095 < (char *)4096) return 2;
    return high < (char *)4096 ? 3 : 0;
}
