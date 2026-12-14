// expect-error: 3:39: error: expected a packed record definition, found 'x'
struct Header { int n; };
struct __attribute__((packed)) Header x;
