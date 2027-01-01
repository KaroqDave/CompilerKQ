// expect-error: 2:1: error: only #pragma pack with an alignment of 1 is supported
#pragma pack(push, 2)
int main(void) { return 0; }
