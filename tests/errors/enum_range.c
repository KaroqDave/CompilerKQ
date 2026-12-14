// expect-error: 3:5: error: enum range exceeds 64 bits
enum Flags { NONE = -1,
    ALL = ~0ULL };
