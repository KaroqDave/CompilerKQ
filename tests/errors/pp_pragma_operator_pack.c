// expect-error: 2:1: error: only #pragma pack with an alignment of 1 is supported
_Pragma("/* layout */ pack(4)")
int main(void) { return 0; }
