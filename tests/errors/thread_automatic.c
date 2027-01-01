// expect-error: 2:33: error: a thread-local object in a block must be static or extern
int f(void) { _Thread_local int n; return n; }
