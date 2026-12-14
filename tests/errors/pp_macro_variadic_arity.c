// expect-error: 3:1: error: macro 'F' expects at least 2 arguments, got 1
#define F(x, y, ...) x
F(1)
