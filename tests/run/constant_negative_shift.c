// gcc shifts the two's complement of a negative constant.
static const int mask = ~0 << 4;
static long low = -1L << 63, page = ~0L << 12;
enum { BELOW = -1 << 8, SIGN = -1 << 31 };
struct field { int bits : (-1 << 2) + 8; };
_Static_assert(-3 << 1 == -6, "multiplied");

int main(void) {
    struct field f = {-8};
    switch (mask) {
    case ~0 << 4: break;
    default: return 1;
    }
    return !(mask == -16 && BELOW == -256 && SIGN < 0 && low < 0 && page == -4096 && f.bits == -8);
}
