// expect-error: 2:28: error: unknown escape sequence '\q'
int main(void) { return "ab\q"[2]; }
