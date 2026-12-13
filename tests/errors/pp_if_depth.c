// expect-error: 5:25: error: #if expression is nested too deeply
#define T ! ! ! ! ! ! ! ! ! !
#define H T T T T T T T T T T
#define K H H H H H H H H H H
#if K K K K K K K K K K 1
#endif
