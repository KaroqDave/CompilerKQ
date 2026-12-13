// expect-error: 2:42: error: duplicate member 'b'
struct S { union { int a; int b; }; long b; };
