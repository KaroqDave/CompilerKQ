// expect-error: 3:6: error: division by zero in #if expression
#if 1 /* comment
*/   / 0
#endif
