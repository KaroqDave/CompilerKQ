// expect-error: 4:8: error: expected a macro name after 'defined', found '3'
#define VALUE 3
#define IS(x) defined(x)
#if IS(VALUE)
#endif
