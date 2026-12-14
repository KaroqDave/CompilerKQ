// expect-error: 2:29: error: bit-fields in packed records are not supported
struct Header { char a; int :0; int b; } __attribute__((packed));
