unsigned long product = 0xfffffffffffffff0ULL * 0xfffffffffffffff1ULL;
long quotient = (1L << 59) / -16L;
unsigned int wrap = -3U + 1U;
short truncated = (short)(17.75 - 21.5);
unsigned char low = (unsigned char)(-1L);
double rounded = (0x1p24f + 1.0f) - 0x1p24f;
float fraction = 5.0 / 8;
_Bool truth = -0.5;
int selected = 0.0 ? 1 / 0 : (0.25f < .5 && -1L < 1U);
int table[(1ULL << 33) >> 31];

int main(void) {
    if (product != 240 || quotient != -36028797018963968L) return 1;
    if (wrap != 4294967294U || truncated != -3 || low != 255) return 2;
    if (rounded != 0.0 || fraction != 0x1.4p-1f) return 3;
    if (!truth || !selected || sizeof(table) != 16) return 4;
    return 0;
}
