// expect-error: 3:1: error: #pragma pack is not supported
#define PACK _Pragma("pack(1)")
PACK
int main(void) { return 0; }
