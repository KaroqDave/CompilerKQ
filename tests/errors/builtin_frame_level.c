// expect-error: 2:48: error: only the current frame is supported
void *f(void) { return __builtin_frame_address(1); }
