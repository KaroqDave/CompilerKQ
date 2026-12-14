// Older gcc releases require explicit values at these boundaries.
#if defined(__KQCC__) || __GNUC__ >= 16
enum A { LIMIT = 2147483647, ABOVE };
enum B { MASK = 0xffffffffu, CARRY };
#else
enum A { LIMIT = 2147483647, ABOVE = 2147483648u };
enum B { MASK = 0xffffffffu, CARRY = 4294967296UL };
#endif

int main(void) {
    enum A a = ABOVE;
    enum B b = CARRY;
    if (a != 2147483648L || sizeof(a) != 4) return 1;
    return b != 4294967296L || sizeof(b) != 8;
}
