struct Flags {
    unsigned int prefix : 5;
    signed int value : 9;
    _Bool present : 1;
    unsigned int tail : 13;
} flags = { 17, -100, 8, 0x1357 };

int main(void) {
    if (flags.prefix != 17 || flags.value != -100) return 1;
    if (flags.present != 1 || flags.tail != 0x1357) return 2;
    return 0;
}
