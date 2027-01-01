// expect-error: 3:1: error: _Atomic requires a complete type of 1, 2, 4 or 8 bytes
typedef int row[2];
_Atomic row x;
