// BusyBox uses gcc's signed shift into the sign bit for this flag.
enum FileFlags {
    FORCE = 1 << 3,
    IGNORE_CHMOD_ERR = 1 << 31,
    BOTH = IGNORE_CHMOD_ERR | FORCE
};

_Static_assert(_Generic(IGNORE_CHMOD_ERR, int: 1, default: 0), "signed flag");
_Static_assert(IGNORE_CHMOD_ERR == -2147483647 - 1, "sign bit");
static long mask = BOTH;

int main(void) {
    enum FileFlags flags = BOTH;
    if (flags >= 0 || flags != mask || mask != -2147483640L) return 1;
    return (flags & ~FORCE) != IGNORE_CHMOD_ERR;
}
