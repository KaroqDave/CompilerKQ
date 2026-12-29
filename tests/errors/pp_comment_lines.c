// expect-error: 5:6: error: division by zero in #if expression
#if 1 /* start
  text inside the comment
  more text
*/   / 0
#endif
