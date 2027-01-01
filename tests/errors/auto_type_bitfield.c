// expect-error: 3:37: error: invalid initializer for __auto_type
struct s { int b : 3; };
int f(struct s x) { __auto_type y = x.b; return y; }
