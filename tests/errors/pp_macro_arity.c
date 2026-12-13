// expect-error: 3:1: error: macro 'F' expects 2 arguments, got 1
#define F(x, y) ((x) + (y))
F(1)
