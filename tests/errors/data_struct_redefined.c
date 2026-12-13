// expect-error: 3:1: error: redefinition of struct
struct S { int a; };
struct S { int b; };
