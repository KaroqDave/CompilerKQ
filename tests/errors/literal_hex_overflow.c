// expect-error: 2:26: error: escape sequence exceeds 255
int main(void) { return "\x000100"[0]; }
