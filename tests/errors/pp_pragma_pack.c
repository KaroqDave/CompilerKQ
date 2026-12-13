// expect-error: 2:1: error: #pragma pack is not supported
#pragma pack(push, 1)
struct H { char a; int b; short c; };
#pragma pack(pop)
int main(void) { return sizeof(struct H); }
