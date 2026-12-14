enum Mixed {
    LOW = -1,
    HIGH = 1u << 31,
    NEXT,
    DURING = _Generic(HIGH, unsigned int: 1, default: 0),
    NESTED = sizeof(enum { INNER = 3 })
};
_Static_assert(DURING == 1, "initializer type before closing brace");
_Static_assert(_Generic(HIGH, long: 1, default: 0), "signed range");
_Static_assert(_Generic(INNER, int: 1, default: 0), "independent nested enum");

enum Wide { BIT = 1ULL << 63, LAST = ~0ULL };
_Static_assert(_Generic(BIT, unsigned long: 1, default: 0), "unsigned range");

int main(void) {
    enum Mixed value = NEXT;
    enum Wide top = LAST;
    if (value + LOW != 2147483648L || value <= LOW) return 1;
    if (top - BIT != 9223372036854775807L) return 2;
    return sizeof(value) != 8 || sizeof(top) != 8;
}
