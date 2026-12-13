// expect-error: 2:42: error: struct is too large
struct S { char padding[2147483646]; int x; };
