// expect-error: 2:20: error: use the named variadic parameter instead of '__VA_ARGS__'
#define F(args...) __VA_ARGS__
