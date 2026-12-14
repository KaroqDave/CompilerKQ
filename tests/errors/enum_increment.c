// expect-error: 3:5: error: enumerator increment exceeds 64 bits
enum Flags { ALL = ~0ULL,
    NEXT };
