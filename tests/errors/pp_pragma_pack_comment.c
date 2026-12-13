// expect-error: 2:1: error: #pragma pack is not supported
_Pragma("/* layout */ pack(1)")
int main(void) { return 0; }
