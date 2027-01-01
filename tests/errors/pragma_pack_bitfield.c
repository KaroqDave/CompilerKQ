// expect-error: 3:16: error: bit-fields in packed records are not supported
#pragma pack(1)
struct s { int a : 3; };
