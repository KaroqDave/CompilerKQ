// expect-error: 2:7: error: signed integer overflow in #if expression
#if 1 + 9223372036854775807LL
#endif
