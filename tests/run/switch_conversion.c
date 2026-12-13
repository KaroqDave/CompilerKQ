int wide(unsigned long n) {
    switch (n) {
    case -1: return 1;
    case 0xffffffffU: return 2;
    case 0x100000001L: return 4;
    case 1: return 8;
    }
    return 0;
}

int main(void) {
    signed char c = -1;
    unsigned int u = 0xffffffffU;
    int flags = 0;
    switch (c) {
    case -1: flags += 16; break;
    case 255: return 0;
    }
    switch (u) {
    case -1: flags += 32;
    }
    return flags + wide(-1) + wide(u) + wide(0x100000001L) + wide(1);
}
