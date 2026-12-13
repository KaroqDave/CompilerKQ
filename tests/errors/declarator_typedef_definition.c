// expect-error: 3:4: error: a function definition requires a parameter list
typedef int Fn(void);
Fn f { return 1; }
