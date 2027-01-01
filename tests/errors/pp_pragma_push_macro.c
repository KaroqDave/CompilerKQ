// expect-error: 2:1: error: expected a macro name in quotes after push_macro
#pragma push_macro(NAME)
int main(void) { return 0; }
