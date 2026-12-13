// expect-error: 2:7: error: shift count outside 0..63 in #if expression
#if 1 << 64
#endif
