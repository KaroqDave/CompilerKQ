// expect-error: 2:8: error: enumerator must be an integer constant
enum { FLAG = -3 << 31 };
