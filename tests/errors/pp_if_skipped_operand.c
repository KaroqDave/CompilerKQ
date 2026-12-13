// expect-error: 2:15: error: expected an operand in #if expression, found ')'
#if 0 && (1 + )
#endif
