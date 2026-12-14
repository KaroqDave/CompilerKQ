// expect-error: 3:8: error: enumerator must be an integer constant
int bit;
enum { FLAG = 1u << bit };
