// expect-error: 2:40: error: aligned fields in packed records are not supported
struct __attribute__((packed)) S { int x __attribute__((aligned(4))); };
